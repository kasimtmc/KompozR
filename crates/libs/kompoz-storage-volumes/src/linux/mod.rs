//! (stage 19) The storage volumes on Linux: the mounts of `/proc/self/mountinfo` a file manager shows (GIO's rule,
//! about: the root as the primary volume; what is mounted under `/media`, `/run/media`, `/mnt` and the home folder;
//! removable drives, discs and network shares wherever they are; not the system's own mount points nor the virtual file
//! systems, nor a bind mount of a folder), each one's label and UUID from `/dev/disk/by-label` and `by-uuid`, whether it
//! is removable (and a USB drive, an SD card, a disc) from `/sys/dev/block`, its sizes from `statvfs`. The kernel marks
//! the file (`POLLPRI`) as mounts change: a thread of its own waits for it and tells the change.
//!
//! What a mount is and which are shown is plain Rust (tested here on any mount table); reading the system's files is
//! all that is left.
//!
//! (stage 21) UDisks2 ([`udisks`]) adds what the mount table can't tell: the drives plugged in and not mounted, the
//! encrypted volumes locked, what can be done to each volume, and the actions themselves (mount, unmount, eject,
//! unlock); its signals tell those changes too, heard on a thread of their own. Without UDisks2 (a container, a
//! minimal system) the mounts are listed as before and the actions aren't supported.

pub(crate) mod processes;
pub(crate) mod udisks;

use crate::{
    PlatformStorageVolumes, StorageVolume, StorageVolumeAction, StorageVolumeError, StorageVolumeKind,
    StorageVolumeState, VolumeWatch, VolumesChanged,
};
use kompoz_platform_sys::linux::dbus::{Connection, MatchRule, MessageType};
use kompoz_platform_sys::linux::sys;
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A line of `/proc/self/mountinfo`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Mount {
    pub major: u32,
    pub minor: u32,
    /// The folder of its file system that is mounted (`/` but for a bind mount of a folder).
    pub root: String,
    pub mount_point: String,
    pub read_only: bool,
    pub fs_type: String,
    pub source: String,
}

/// `\040`-style escapes (a space, a tab, a newline, a backslash in a path) taken out.
fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 3 < b.len() && b[i + 1..i + 4].iter().all(|c| (b'0'..=b'7').contains(c)) {
            let n = (b[i + 1] - b'0') as u32 * 64 + (b[i + 2] - b'0') as u32 * 8 + (b[i + 3] - b'0') as u32;
            out.push(n as u8);
            i += 4;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The mounts of a `mountinfo` file, in its order (lines it can't read left out).
pub fn parse_mountinfo(text: &str) -> Vec<Mount> {
    text.lines()
        .filter_map(|line| {
            let (before, after) = line.split_once(" - ")?;
            let mut f = before.split(' ');
            let (_id, _parent, dev, root, mount_point, options) =
                (f.next()?, f.next()?, f.next()?, f.next()?, f.next()?, f.next()?);
            let (major, minor) = dev.split_once(':')?;
            let mut a = after.split(' ');
            let (fs_type, source) = (a.next()?, a.next().unwrap_or(""));
            Some(Mount {
                major: major.parse().ok()?,
                minor: minor.parse().ok()?,
                root: unescape(root),
                mount_point: unescape(mount_point),
                read_only: options.split(',').any(|o| o == "ro"),
                fs_type: fs_type.to_string(),
                source: unescape(source),
            })
        })
        .collect()
}

/// File systems that are no one's files (the kernel's, a sandbox's, a package's image).
const VIRTUAL: &[&str] = &[
    "proc",
    "sysfs",
    "devtmpfs",
    "devpts",
    "tmpfs",
    "ramfs",
    "cgroup",
    "cgroup2",
    "securityfs",
    "debugfs",
    "tracefs",
    "pstore",
    "efivarfs",
    "bpf",
    "mqueue",
    "hugetlbfs",
    "configfs",
    "fusectl",
    "binfmt_misc",
    "autofs",
    "nsfs",
    "rpc_pipefs",
    "overlay",
    "squashfs",
    "selinuxfs",
    "nfsd",
    "fuse.portal",
    "fuse.gvfsd-fuse",
    "fuse.xdg-document-portal",
    "fuse.snapfuse",
    "fuse.lxcfs",
    "fuse.appimagelauncherfs",
    "zram",
    "virtiofs",
    "ecryptfs",
];

/// File systems on the network.
const NETWORK: &[&str] = &[
    "nfs",
    "nfs4",
    "cifs",
    "smb3",
    "smbfs",
    "fuse.sshfs",
    "sshfs",
    "davfs",
    "fuse.davfs",
    "fuse.rclone",
    "afs",
    "ceph",
    "glusterfs",
    "9p",
];

/// The system's own mount points (GIO's "system internal" ones), the root aside: not shown, nor what is under them
/// (but `/run/media`).
const SYSTEM: &[&str] = &[
    "/bin",
    "/boot",
    "/efi",
    "/dev",
    "/etc",
    "/home",
    "/lib",
    "/lib64",
    "/opt",
    "/proc",
    "/root",
    "/run",
    "/sbin",
    "/srv",
    "/snap",
    "/sys",
    "/tmp",
    "/usr",
    "/var",
    "/nix",
    "/gnu",
    "/recovery",
    "/swap",
];

/// What the system says of a mount's device.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct DeviceInfo {
    /// Its device file, links followed (`/dev/sdb1`, `/dev/dm-0`).
    pub device: Option<String>,
    pub label: Option<String>,
    pub uuid: Option<String>,
    /// Its disk says it is removable (`/sys/block/<disk>/removable`).
    pub removable: bool,
    /// Its disk is on a USB bus.
    pub usb: bool,
    /// Its disk is an MMC/SD card.
    pub mmc: bool,
    /// Its disk is an optical drive (`sr*`).
    pub optical: bool,
}

fn is_under(path: &str, dir: &str) -> bool {
    let dir = dir.trim_end_matches('/');
    path == dir || path.starts_with(dir) && path[dir.len()..].starts_with('/')
}

/// Whether a mount is one a file manager shows.
pub fn is_shown(m: &Mount, info: &DeviceInfo, home: Option<&str>) -> bool {
    // (the root whatever it is: a container's overlay too)
    if m.mount_point == "/" {
        return true;
    }
    if VIRTUAL.contains(&m.fs_type.as_str()) {
        return false;
    }
    let network = NETWORK.contains(&m.fs_type.as_str());
    // (a bind mount of a folder: shown where the folder is)
    if m.root != "/" && !network {
        return false;
    }
    let user_place = ["/media", "/run/media", "/mnt"].iter().any(|d| is_under(&m.mount_point, d))
        || home.is_some_and(|h| h.len() > 1 && is_under(&m.mount_point, h) && m.mount_point != h.trim_end_matches('/'));
    if user_place {
        return true;
    }
    if SYSTEM.iter().any(|d| is_under(&m.mount_point, d)) {
        return false;
    }
    network || info.removable || info.usb || info.optical
}

/// The volumes of `mounts` (each shown one; a device mounted twice, once), the primary first: `info` says what a
/// mount's device is, `space` a mount point's sizes.
pub fn volumes_of(
    mounts: &[Mount],
    info: impl Fn(&Mount) -> DeviceInfo,
    space: impl Fn(&str) -> Option<(u64, u64)>,
    home: Option<&str>,
) -> Vec<StorageVolume> {
    let mut volumes: Vec<StorageVolume> = Vec::new();
    let mut sources: Vec<String> = Vec::new();
    for m in mounts {
        let i = info(m);
        if !is_shown(m, &i, home) {
            continue;
        }
        let network = NETWORK.contains(&m.fs_type.as_str());
        if !network && m.source.starts_with('/') {
            if sources.contains(&m.source) {
                continue;
            }
            sources.push(m.source.clone());
        }
        let kind = if network {
            StorageVolumeKind::Network
        } else if i.optical || m.fs_type == "iso9660" || m.fs_type == "udf" {
            StorageVolumeKind::Optical
        } else if i.usb {
            StorageVolumeKind::Usb
        } else if i.mmc && i.removable {
            StorageVolumeKind::SdCard
        } else if i.removable {
            StorageVolumeKind::Other
        } else {
            StorageVolumeKind::Internal
        };
        let primary = m.mount_point == "/";
        let description = i.label.clone().filter(|l| !l.is_empty()).unwrap_or_else(|| {
            if primary {
                "File System".to_string()
            } else if network {
                m.source.clone()
            } else {
                Path::new(&m.mount_point)
                    .file_name()
                    .map_or_else(|| m.mount_point.clone(), |n| n.to_string_lossy().into_owned())
            }
        });
        let (total, free) = space(&m.mount_point).unwrap_or((0, 0));
        volumes.push(StorageVolume {
            // (the UUID, else the device: what UDisks2's unmounted volume is named by too)
            id: i.uuid.clone().or_else(|| i.device.clone()).unwrap_or_else(|| m.mount_point.clone()),
            uuid: i.uuid.clone(),
            description,
            directory: Some(m.mount_point.clone()),
            is_primary: primary,
            is_removable: i.removable || i.usb || i.optical || kind == StorageVolumeKind::Optical,
            is_emulated: false,
            state: if m.read_only { StorageVolumeState::MountedReadOnly } else { StorageVolumeState::Mounted },
            kind,
            file_system: m.fs_type.clone(),
            total_bytes: total.min(i64::MAX as u64) as i64,
            free_bytes: free.min(i64::MAX as u64) as i64,
            actions: Vec::new(),
        });
    }
    volumes.sort_by(|a, b| (!a.is_primary, &a.directory).cmp(&(!b.is_primary, &b.directory)));
    volumes
}

// ---- The system's files ----

/// `/dev/disk/<by>`'s names, by the device each links to (their `\x20`-style escapes taken out).
fn disk_links(by: &str) -> Vec<(PathBuf, String)> {
    let Ok(dir) = std::fs::read_dir(Path::new("/dev/disk").join(by)) else { return Vec::new() };
    dir.flatten()
        .filter_map(|e| {
            let target = std::fs::canonicalize(e.path()).ok()?;
            Some((target, unescape_hex(&e.file_name().to_string_lossy())))
        })
        .collect()
}

/// udev's `\x20`-style escapes in a link's name taken out.
fn unescape_hex(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\'
            && b.get(i + 1) == Some(&b'x')
            && i + 3 < b.len()
            && let Some(n) = std::str::from_utf8(&b[i + 2..i + 4]).ok().and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(n);
            i += 4;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What `/sys` and `/dev/disk` say of a mount's device.
fn device_info(m: &Mount, labels: &[(PathBuf, String)], uuids: &[(PathBuf, String)]) -> DeviceInfo {
    let mut info = DeviceInfo::default();
    if m.source.starts_with("/dev/")
        && let Ok(device) = std::fs::canonicalize(&m.source)
    {
        info.label = labels.iter().find(|(t, _)| *t == device).map(|(_, l)| l.clone());
        info.uuid = uuids.iter().find(|(t, _)| *t == device).map(|(_, u)| u.clone());
        info.device = Some(device.to_string_lossy().into_owned());
    }
    if m.major == 0 {
        return info; // (no block device: a network share, a FUSE file system)
    }
    let Ok(sys) = std::fs::canonicalize(format!("/sys/dev/block/{}:{}", m.major, m.minor)) else { return info };
    // (a partition's disk is its folder's parent)
    let disk = if sys.join("partition").exists() {
        sys.parent().map(Path::to_path_buf).unwrap_or(sys.clone())
    } else {
        sys.clone()
    };
    info.removable = std::fs::read_to_string(disk.join("removable")).is_ok_and(|r| r.trim() == "1");
    let path = disk.to_string_lossy();
    info.usb = path.contains("/usb");
    info.mmc = path.contains("/mmc");
    info.optical = disk.file_name().is_some_and(|n| n.to_string_lossy().starts_with("sr"));
    info
}

fn read_volumes() -> Vec<StorageVolume> {
    let text = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    let mounts = parse_mountinfo(&text);
    let (labels, uuids) = (disk_links("by-label"), disk_links("by-uuid"));
    let home = std::env::var("HOME").ok();
    volumes_of(&mounts, |m| device_info(m, &labels, &uuids), |p| sys::file_system_space(p).ok(), home.as_deref())
}

/// The mounts as the process's storage volumes, with what UDisks2 on the bus at `bus` (the system bus's) adds.
pub struct LinuxVolumes {
    pub bus: String,
}

impl LinuxVolumes {
    /// UDisks2's on the system bus.
    pub fn system() -> LinuxVolumes {
        LinuxVolumes { bus: kompoz_platform_sys::linux::dbus::system_bus_address() }
    }

    fn udisks(&self) -> Result<udisks::Client, StorageVolumeError> {
        udisks::Client::open(&self.bus)
    }
}

/// A thread waiting for the mount table, or for UDisks2's signals; dropped, it is woken and ends.
struct Waiter {
    wake: Arc<OwnedFd>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Waiter {
    fn drop(&mut self) {
        let _ = sys::eventfd_write(self.wake.as_fd(), 1);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The two waits.
struct Watch {
    _mounts: Option<Waiter>,
    _udisks: Option<Waiter>,
}

impl VolumeWatch for Watch {}

/// `wait` run on a thread of its own named `name`, given the eventfd that ends it.
fn waiter(name: &str, wait: impl FnOnce(&OwnedFd) + Send + 'static) -> Option<Waiter> {
    let wake = Arc::new(sys::eventfd().ok()?);
    let w = wake.clone();
    let thread = std::thread::Builder::new().name(name.into()).spawn(move || wait(&w)).ok()?;
    Some(Waiter { wake, thread: Some(thread) })
}

impl PlatformStorageVolumes for LinuxVolumes {
    fn volumes(&self) -> Vec<StorageVolume> {
        let mut volumes = read_volumes();
        if let Ok(objects) = self.udisks().and_then(|mut c| c.objects()) {
            udisks::merge(&mut volumes, &objects);
        }
        volumes
    }

    fn watch(&self, changed: VolumesChanged) -> Option<Box<dyn VolumeWatch>> {
        let table = std::fs::File::open("/proc/self/mountinfo").ok()?;
        let on_mount = changed.clone();
        let mounts = waiter("kompoz-mounts", move |wake| {
            loop {
                match sys::wait_priority(table.as_fd(), wake.as_fd()) {
                    Ok(true) => on_mount(),
                    Ok(false) => {}
                    Err(_) => return,
                }
                // (woken to end)
                if sys::eventfd_read(wake.as_fd()).is_ok_and(|n| n > 0) {
                    return;
                }
            }
        });
        // (UDisks2's signals: a drive plugged in, a volume unlocked; none without it)
        let udisks = Connection::open(&self.bus).ok().and_then(|mut bus| {
            bus.add_match(&MatchRule::signal().sender(udisks::UDISKS)).ok()?;
            waiter("kompoz-udisks", move |wake| {
                while let Ok(Some(m)) = bus.read(None, Some(wake.as_fd())) {
                    if m.kind == MessageType::Signal {
                        changed();
                    }
                }
            })
        });
        if mounts.is_none() && udisks.is_none() {
            return None;
        }
        Some(Box::new(Watch { _mounts: mounts, _udisks: udisks }))
    }

    fn supports(&self, _: StorageVolumeAction) -> bool {
        self.udisks().is_ok_and(|mut c| c.is_there())
    }

    fn mount(&self, volume: &StorageVolume) -> Result<String, StorageVolumeError> {
        self.udisks()?.mount(volume)
    }

    fn unmount(&self, volume: &StorageVolume) -> Result<(), StorageVolumeError> {
        self.udisks()?.unmount(volume)
    }

    fn eject(&self, volume: &StorageVolume) -> Result<(), StorageVolumeError> {
        self.udisks()?.eject(volume)
    }

    fn unlock(&self, volume: &StorageVolume, passphrase: &str) -> Result<StorageVolume, StorageVolumeError> {
        self.udisks()?.unlock(volume, passphrase)
    }
}

/// The mounts as the process's storage volumes (set as the platform starts).
pub fn install() {
    crate::set_storage_volumes_backend(Some(Arc::new(LinuxVolumes::system())));
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "\
22 1 0:21 / /proc rw,nosuid shared:5 - proc proc rw
26 1 259:2 / / rw,relatime shared:1 - ext4 /dev/nvme0n1p2 rw
27 26 259:1 / /boot/efi rw,relatime shared:2 - vfat /dev/nvme0n1p1 rw
28 26 259:3 / /home rw,relatime shared:3 - ext4 /dev/nvme0n1p3 rw
40 26 0:35 / /tmp rw shared:20 - tmpfs tmpfs rw
50 26 8:17 / /run/media/kasim/My\\040Stick rw,nosuid shared:30 - vfat /dev/sdb1 rw
51 26 8:17 / /mnt/again rw shared:31 - vfat /dev/sdb1 rw
52 26 0:50 / /mnt/nas rw shared:32 - cifs //nas/share rw
53 26 259:2 /srv/data /home/kasim/data rw shared:33 - ext4 /dev/nvme0n1p2 rw
54 26 11:0 / /run/media/kasim/DISC ro shared:34 - iso9660 /dev/sr0 ro
55 26 7:3 / /snap/core/1 ro shared:35 - squashfs /dev/loop3 ro
56 26 179:1 / /data rw shared:36 - exfat /dev/mmcblk0p1 rw
57 26 8:33 / /var/lib/docker rw shared:37 - ext4 /dev/sdc1 rw
";

    fn info(m: &Mount) -> DeviceInfo {
        match m.source.as_str() {
            "/dev/sdb1" => DeviceInfo {
                label: Some("My Stick".into()),
                uuid: Some("AB12-CD34".into()),
                usb: true,
                ..Default::default()
            },
            "/dev/sr0" => {
                DeviceInfo { optical: true, removable: true, device: Some("/dev/sr0".into()), ..Default::default() }
            }
            "/dev/mmcblk0p1" => {
                DeviceInfo { mmc: true, removable: true, uuid: Some("SD-1".into()), ..Default::default() }
            }
            "/dev/nvme0n1p2" => DeviceInfo { uuid: Some("root-uuid".into()), ..Default::default() },
            _ => DeviceInfo::default(),
        }
    }

    #[test]
    fn the_table_is_read_with_its_escapes() {
        let m = parse_mountinfo(TABLE);
        assert_eq!(m.len(), 13);
        assert_eq!(m[5].mount_point, "/run/media/kasim/My Stick");
        assert_eq!((m[5].major, m[5].minor, m[5].fs_type.as_str()), (8, 17, "vfat"));
        assert!(m[9].read_only && !m[1].read_only);
        assert_eq!(m[8].root, "/srv/data");
        assert_eq!(unescape_hex("My\\x20Stick"), "My Stick");
    }

    #[test]
    fn a_file_manager_s_volumes_are_shown() {
        let mounts = parse_mountinfo(TABLE);
        let v = volumes_of(&mounts, info, |p| Some((if p == "/" { 1000 } else { 100 }, 40)), Some("/home/kasim"));
        let dirs: Vec<&str> = v.iter().map(|v| v.directory.as_deref().unwrap()).collect();
        assert_eq!(dirs, ["/", "/data", "/mnt/nas", "/run/media/kasim/DISC", "/run/media/kasim/My Stick"]);
        let root = &v[0];
        assert!(root.is_primary && !root.is_removable);
        assert_eq!(
            (root.description.as_str(), root.id.as_str(), root.total_bytes, root.used_bytes()),
            ("File System", "root-uuid", 1000, 960)
        );
        assert_eq!((v[1].kind, v[1].is_removable), (StorageVolumeKind::SdCard, true));
        assert_eq!(
            (v[2].kind, v[2].description.as_str(), v[2].uuid.clone()),
            (StorageVolumeKind::Network, "//nas/share", None)
        );
        assert_eq!((v[3].kind, v[3].state), (StorageVolumeKind::Optical, StorageVolumeState::MountedReadOnly));
        assert_eq!(
            (v[4].kind, v[4].description.as_str(), v[4].id.as_str()),
            (StorageVolumeKind::Usb, "My Stick", "AB12-CD34")
        );
        assert!(v[4].is_removable);
    }

    #[test]
    fn the_running_system_s_volumes_are_read() {
        // (whatever this machine has: the root at least, its sizes known)
        // (the mount table alone: no bus, the system's UDisks2 not asked)
        let v = LinuxVolumes { bus: "unix:path=/nonexistent/kompoz-bus".into() }.volumes();
        assert!(v.first().is_some_and(|r| r.is_primary && r.total_bytes > 0), "{v:?}");
    }
}
