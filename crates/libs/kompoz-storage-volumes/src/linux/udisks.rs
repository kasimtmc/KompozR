//! (stage 21) UDisks2 on the system bus, through the core's own D-Bus client: its block devices, file systems,
//! encrypted volumes and drives (`GetManagedObjects`), the volumes a file manager offers to mount or unlock that
//! `/proc/self/mountinfo` doesn't have (a drive plugged in and not mounted, a LUKS volume locked), what each mounted
//! one can have done to it, and the actions: `Filesystem.Mount` and `Unmount`, `Encrypted.Unlock` and `Lock`,
//! `Drive.Eject` and `PowerOff`. Each call allows polkit's interactive authentication (the message's flag, and
//! `auth.no_user_interaction` false), so the desktop's agent asks the user where the system's policy wants it.
//!
//! What its objects mean is plain Rust (tested here on objects of a test's own); the calls are tested against a
//! UDisks2 of a test's own on a private bus (never the system's, never a real disk).

use super::processes::processes_using;
use crate::{StorageVolume, StorageVolumeAction, StorageVolumeError, StorageVolumeKind, StorageVolumeState};
use kompoz_platform_sys::linux::dbus::message::ALLOW_INTERACTIVE_AUTHORIZATION;
use kompoz_platform_sys::linux::dbus::{self, Connection, Message, Type, Value};
use std::time::Duration;

pub const UDISKS: &str = "org.freedesktop.UDisks2";
pub const ROOT: &str = "/org/freedesktop/UDisks2";
pub const OBJECT_MANAGER: &str = "org.freedesktop.DBus.ObjectManager";
pub const BLOCK: &str = "org.freedesktop.UDisks2.Block";
pub const FILESYSTEM: &str = "org.freedesktop.UDisks2.Filesystem";
pub const ENCRYPTED: &str = "org.freedesktop.UDisks2.Encrypted";
pub const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
/// How long UDisks2 may take to list its objects (it is started as it is first asked).
const LIST_TIMEOUT: Duration = Duration::from_secs(10);
/// How long an action is waited for: the user's authentication with it, as long as they take.
const ACTION_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// A block device (`org.freedesktop.UDisks2.Block`, with its `Filesystem` and `Encrypted` parts).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Block {
    pub path: String,
    /// Its device file (`/dev/sdb1`).
    pub device: String,
    pub preferred_device: String,
    pub symlinks: Vec<String>,
    pub uuid: String,
    pub label: String,
    /// Its content's type (`vfat`, `ext4`, `crypto_LUKS`).
    pub id_type: String,
    /// What its content is (`filesystem`, `crypto`, `other`).
    pub id_usage: String,
    pub size: u64,
    /// Its drive's object (`/`: none, a cleartext device's).
    pub drive: String,
    /// The encrypted block it is the cleartext of (`/`: none).
    pub crypto_backing: String,
    pub hint_ignore: bool,
    /// The system's own (a fixed disk's): not offered.
    pub hint_system: bool,
    pub hint_name: String,
    /// Its file system's mount points (none: not a file system UDisks2 mounts).
    pub filesystem: Option<Vec<String>>,
    /// Its cleartext device, if it is encrypted (`/`: locked).
    pub cleartext: Option<String>,
}

/// A drive (`org.freedesktop.UDisks2.Drive`).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Drive {
    pub path: String,
    pub removable: bool,
    pub media_removable: bool,
    pub ejectable: bool,
    pub can_power_off: bool,
    pub optical: bool,
    /// `usb`, `sdio`, `ieee1394` (empty: another).
    pub connection_bus: String,
    /// Its medium (`thumb`, `flash_sd`, `optical_cd`; empty where not known).
    pub media: String,
}

/// UDisks2's objects.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Objects {
    pub blocks: Vec<Block>,
    pub drives: Vec<Drive>,
}

/// A property out of its variant.
fn prop<'a>(props: &'a Value, name: &str) -> Option<&'a Value> {
    props.get(name).map(Value::unwrap_variants)
}

fn text(props: &Value, name: &str) -> String {
    prop(props, name).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn flag(props: &Value, name: &str) -> bool {
    prop(props, name).and_then(Value::as_bool).unwrap_or(false)
}

/// A byte string's text (`ay`, ended by a NUL).
fn bytes(v: &Value) -> String {
    let b: Vec<u8> = v.items().unwrap_or_default().iter().filter_map(Value::as_u8).take_while(|&b| b != 0).collect();
    String::from_utf8_lossy(&b).into_owned()
}

fn byte_strings(props: &Value, name: &str) -> Vec<String> {
    prop(props, name).and_then(Value::items).unwrap_or_default().iter().map(bytes).filter(|s| !s.is_empty()).collect()
}

/// The objects of `GetManagedObjects`' reply (`a{oa{sa{sv}}}`).
pub fn parse_objects(managed: &Value) -> Objects {
    let mut objects = Objects::default();
    for (path, interfaces) in managed.items().unwrap_or_default().iter().filter_map(Value::entry) {
        let Some(path) = path.as_str() else { continue };
        if let Some(b) = interfaces.get(BLOCK) {
            objects.blocks.push(Block {
                path: path.to_string(),
                device: prop(b, "Device").map(bytes).unwrap_or_default(),
                preferred_device: prop(b, "PreferredDevice").map(bytes).unwrap_or_default(),
                symlinks: byte_strings(b, "Symlinks"),
                uuid: text(b, "IdUUID"),
                label: text(b, "IdLabel"),
                id_type: text(b, "IdType"),
                id_usage: text(b, "IdUsage"),
                size: prop(b, "Size").and_then(Value::as_u64).unwrap_or(0),
                drive: text(b, "Drive"),
                crypto_backing: text(b, "CryptoBackingDevice"),
                hint_ignore: flag(b, "HintIgnore"),
                hint_system: flag(b, "HintSystem"),
                hint_name: text(b, "HintName"),
                filesystem: interfaces.get(FILESYSTEM).map(|f| byte_strings(f, "MountPoints")),
                cleartext: interfaces.get(ENCRYPTED).map(|e| {
                    let c = text(e, "CleartextDevice");
                    if c.is_empty() { "/".into() } else { c }
                }),
            });
        }
        if let Some(d) = interfaces.get(DRIVE) {
            objects.drives.push(Drive {
                path: path.to_string(),
                removable: flag(d, "Removable"),
                media_removable: flag(d, "MediaRemovable"),
                ejectable: flag(d, "Ejectable"),
                can_power_off: flag(d, "CanPowerOff"),
                optical: flag(d, "Optical"),
                connection_bus: text(d, "ConnectionBus"),
                media: text(d, "Media"),
            });
        }
    }
    objects
}

/// A size as GIO writes it for a volume without a name ("15.9 GB").
pub fn size_text(bytes: u64) -> String {
    if bytes < 1000 {
        return format!("{bytes} bytes");
    }
    let mut size = bytes as f64 / 1000.0;
    for unit in ["kB", "MB", "GB", "TB", "PB"] {
        if size < 1000.0 || unit == "PB" {
            return format!("{size:.1} {unit}");
        }
        size /= 1000.0;
    }
    unreachable!()
}

impl Objects {
    pub fn block(&self, path: &str) -> Option<&Block> {
        self.blocks.iter().find(|b| b.path == path)
    }

    /// The drive a block is on (a cleartext device's: its encrypted block's).
    pub fn drive_of(&self, block: &Block) -> Option<&Drive> {
        if block.drive != "/"
            && let Some(d) = self.drives.iter().find(|d| d.path == block.drive)
        {
            return Some(d);
        }
        let backing = self.block(&block.crypto_backing).filter(|b| b.path != block.path)?;
        self.drive_of(backing)
    }

    /// The cleartext block of an encrypted one that is unlocked.
    fn cleartext_of(&self, block: &Block) -> Option<&Block> {
        block.cleartext.as_deref().filter(|c| *c != "/").and_then(|c| self.block(c))
    }

    /// The block a volume is: the file system mounted at its directory, else the one of its UUID, else of its
    /// device (its id).
    pub fn find(&self, v: &StorageVolume) -> Option<&Block> {
        let at = |b: &&Block| {
            v.directory.as_ref().is_some_and(|d| b.filesystem.as_ref().is_some_and(|points| points.contains(d)))
        };
        let uuid = |b: &&Block| !b.uuid.is_empty() && (v.uuid.as_deref() == Some(&b.uuid) || v.id == b.uuid);
        let device = |b: &&Block| {
            !v.id.is_empty() && (b.device == v.id || b.preferred_device == v.id || b.symlinks.contains(&v.id))
        };
        self.blocks
            .iter()
            .find(at)
            .or_else(|| self.blocks.iter().find(uuid))
            .or_else(|| self.blocks.iter().find(device))
    }

    /// Whether a drive can be made safe to take out: it ejects or powers off, and it holds none of the system's
    /// mounted file systems (the root, one UDisks2 hints is the system's).
    pub fn ejectable(&self, drive: &Drive) -> bool {
        let on_drive = |b: &&Block| self.drive_of(b).is_some_and(|d| d.path == drive.path);
        let system = |b: &Block| {
            b.filesystem
                .as_ref()
                .is_some_and(|points| points.iter().any(|p| p == "/") || b.hint_system && !points.is_empty())
        };
        (drive.ejectable || drive.can_power_off) && !self.blocks.iter().filter(on_drive).any(system)
    }

    /// What a block's volume is: its kind and whether it can be taken out.
    fn kind(&self, block: &Block) -> (StorageVolumeKind, bool) {
        let Some(d) = self.drive_of(block) else { return (StorageVolumeKind::Other, false) };
        let removable = d.removable || d.media_removable;
        if d.optical || d.media.starts_with("optical") {
            (StorageVolumeKind::Optical, true)
        } else if (d.media.starts_with("flash_sd") || d.media.starts_with("flash_mmc") || d.connection_bus == "sdio")
            && removable
        {
            (StorageVolumeKind::SdCard, true)
        } else if d.connection_bus == "usb" {
            (StorageVolumeKind::Usb, true)
        } else if removable {
            (StorageVolumeKind::Other, true)
        } else {
            (StorageVolumeKind::Internal, false)
        }
    }

    /// The volume of a block that isn't mounted (a file system, or an encrypted block locked), as offered.
    pub fn volume_of(&self, block: &Block) -> StorageVolume {
        let locked = block.cleartext.as_deref() == Some("/");
        let backing = self.block(&block.crypto_backing);
        let (kind, is_removable) = self.kind(block);
        let description = [&block.label, &block.hint_name]
            .into_iter()
            .chain(backing.map(|b| &b.label))
            .find(|l| !l.is_empty())
            .cloned()
            .unwrap_or_else(|| format!("{} {}", size_text(block.size), if locked { "Encrypted" } else { "Volume" }));
        let mut actions = vec![if locked { StorageVolumeAction::Unlock } else { StorageVolumeAction::Mount }];
        if self.drive_of(block).is_some_and(|d| self.ejectable(d)) {
            actions.push(StorageVolumeAction::Eject);
        }
        StorageVolume {
            id: if block.uuid.is_empty() { block.device.clone() } else { block.uuid.clone() },
            uuid: (!block.uuid.is_empty()).then(|| block.uuid.clone()),
            description,
            directory: None,
            is_primary: false,
            is_removable,
            is_emulated: false,
            state: if locked { StorageVolumeState::Locked } else { StorageVolumeState::Unmounted },
            kind,
            file_system: block.id_type.clone(),
            total_bytes: block.size.min(i64::MAX as u64) as i64,
            free_bytes: 0,
            actions,
        }
    }

    /// Whether a block is offered as a volume to mount or unlock: not ignored, not the system's, an unmounted file
    /// system or a locked encrypted block.
    fn offered(&self, block: &Block) -> bool {
        if block.hint_ignore || block.hint_system {
            return false;
        }
        match (&block.filesystem, block.cleartext.as_deref()) {
            (Some(points), _) => points.is_empty() && block.id_usage == "filesystem",
            (None, Some("/")) => true,
            _ => false,
        }
    }
}

/// The mounted `volumes` (`/proc/self/mountinfo`'s) with what UDisks2 can do to each, and the volumes it offers to
/// mount or unlock added; mounted first (the primary first), then the others by name.
pub fn merge(volumes: &mut Vec<StorageVolume>, objects: &Objects) {
    for v in volumes.iter_mut() {
        let Some(dir) = v.directory.as_deref() else { continue };
        let Some(b) = objects.blocks.iter().find(|b| b.filesystem.as_ref().is_some_and(|p| p.iter().any(|p| p == dir)))
        else {
            continue;
        };
        if dir != "/" && !v.actions.contains(&StorageVolumeAction::Unmount) {
            v.actions.push(StorageVolumeAction::Unmount);
        }
        if objects.drive_of(b).is_some_and(|d| objects.ejectable(d)) && !v.actions.contains(&StorageVolumeAction::Eject)
        {
            v.actions.push(StorageVolumeAction::Eject);
        }
    }
    let mut offered: Vec<StorageVolume> =
        objects.blocks.iter().filter(|b| objects.offered(b)).map(|b| objects.volume_of(b)).collect();
    offered.retain(|o| !volumes.iter().any(|v| v.id == o.id));
    offered.sort_by(|a, b| a.description.cmp(&b.description));
    volumes.extend(offered);
}

// ---- The calls ----

/// The options every call is given: the user may be asked to authenticate.
fn options() -> Value {
    Value::dict(
        Type::String,
        Type::Variant,
        vec![(Value::str("auth.no_user_interaction"), Value::variant(Value::Boolean(false)))],
    )
}

/// What a call's error means; `busy` the mount point whose users a busy one tells, `unlocking` whether a failure
/// may be a wrong passphrase.
pub fn error_of(e: dbus::Error, busy: Option<&str>, unlocking: bool) -> StorageVolumeError {
    let (name, message) = match e {
        dbus::Error::Remote { name, message } => (name, message),
        e => return StorageVolumeError::Failed(e.to_string()),
    };
    let short = name.strip_prefix("org.freedesktop.UDisks2.Error.").unwrap_or("");
    let lower = message.to_ascii_lowercase();
    match short {
        "DeviceBusy" => StorageVolumeError::Busy(busy.map(processes_using).unwrap_or_default()),
        "NotAuthorized" | "NotAuthorizedCanObtain" => StorageVolumeError::NotAuthorized(message),
        "NotAuthorizedDismissed" | "Cancelled" | "AlreadyCancelled" => StorageVolumeError::Cancelled,
        "NotSupported" | "OptionNotPermitted" => StorageVolumeError::NotSupported(message),
        _ if lower.contains("target is busy") || lower.contains("device is busy") => {
            StorageVolumeError::Busy(busy.map(processes_using).unwrap_or_default())
        }
        _ if unlocking
            && (lower.contains("passphrase")
                || lower.contains("operation not permitted")
                || lower.contains("no key available")) =>
        {
            StorageVolumeError::WrongPassphrase
        }
        _ if name == "org.freedesktop.DBus.Error.ServiceUnknown"
            || name == "org.freedesktop.DBus.Error.NameHasNoOwner" =>
        {
            StorageVolumeError::NotSupported(format!("UDisks2 isn't there: {message}"))
        }
        _ if name == "org.freedesktop.DBus.Error.UnknownObject"
            || name == "org.freedesktop.DBus.Error.UnknownMethod" =>
        {
            StorageVolumeError::NotFound
        }
        _ => StorageVolumeError::Failed(if message.is_empty() { name } else { message }),
    }
}

fn is(e: &dbus::Error, short: &str) -> bool {
    e.remote_name().and_then(|n| n.strip_prefix("org.freedesktop.UDisks2.Error.")) == Some(short)
}

/// A connection to UDisks2 on a bus.
pub struct Client {
    bus: Connection,
}

impl Client {
    /// UDisks2 on the bus at `address`.
    pub fn open(address: &str) -> Result<Client, StorageVolumeError> {
        Connection::open(address)
            .map(|bus| Client { bus })
            .map_err(|e| StorageVolumeError::NotSupported(format!("no system bus: {e}")))
    }

    /// Whether UDisks2 is there (running, or started as it is asked).
    pub fn is_there(&mut self) -> bool {
        let ask = |bus: &mut Connection, member: &str, args: Vec<Value>| {
            bus.call_method(
                "org.freedesktop.DBus",
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                member,
                args,
                LIST_TIMEOUT,
            )
        };
        if ask(&mut self.bus, "GetNameOwner", vec![Value::str(UDISKS)]).is_ok() {
            return true;
        }
        ask(&mut self.bus, "ListActivatableNames", vec![]).is_ok_and(|body| {
            body.first().and_then(Value::items).is_some_and(|names| names.iter().any(|n| n.as_str() == Some(UDISKS)))
        })
    }

    /// Its objects now.
    pub fn objects(&mut self) -> Result<Objects, StorageVolumeError> {
        let body = self
            .bus
            .call_method(UDISKS, ROOT, OBJECT_MANAGER, "GetManagedObjects", vec![], LIST_TIMEOUT)
            .map_err(|e| error_of(e, None, false))?;
        Ok(body.first().map(parse_objects).unwrap_or_default())
    }

    /// `interface`'s `member` called on `path` with `args` and the options, the user's authentication allowed.
    fn call(
        &mut self,
        path: &str,
        interface: &str,
        member: &str,
        mut args: Vec<Value>,
    ) -> Result<Vec<Value>, dbus::Error> {
        args.push(options());
        let call = Message::method_call(Some(UDISKS), path, Some(interface), member)
            .with_body(args)
            .with_flags(ALLOW_INTERACTIVE_AUTHORIZATION);
        Ok(self.bus.call(call, ACTION_TIMEOUT)?.body)
    }

    /// The block of `volume`, and the objects it was found in.
    fn find(&mut self, volume: &StorageVolume) -> Result<(Objects, Block), StorageVolumeError> {
        let objects = self.objects()?;
        let block = objects.find(volume).cloned().ok_or(StorageVolumeError::NotFound)?;
        Ok((objects, block))
    }

    /// `volume` mounted: where.
    pub fn mount(&mut self, volume: &StorageVolume) -> Result<String, StorageVolumeError> {
        let (objects, block) = self.find(volume)?;
        let block = match block.cleartext.as_deref() {
            Some("/") => return Err(StorageVolumeError::Locked),
            Some(_) => objects.cleartext_of(&block).cloned().ok_or(StorageVolumeError::NotFound)?,
            None => block,
        };
        let Some(points) = &block.filesystem else {
            return Err(StorageVolumeError::NotSupported(format!("{} has no file system to mount", block.device)));
        };
        if let Some(p) = points.first() {
            return Ok(p.clone());
        }
        match self.call(&block.path, FILESYSTEM, "Mount", vec![]) {
            Ok(body) => Ok(body.first().and_then(Value::as_str).unwrap_or_default().to_string()),
            Err(e) if is(&e, "AlreadyMounted") => {
                let objects = self.objects()?;
                let points = objects.block(&block.path).and_then(|b| b.filesystem.clone()).unwrap_or_default();
                points.into_iter().next().ok_or(StorageVolumeError::NotFound)
            }
            Err(e) => Err(error_of(e, None, false)),
        }
    }

    /// A block's file system unmounted (none, or not mounted: nothing done).
    fn unmount_block(&mut self, block: &Block) -> Result<(), StorageVolumeError> {
        let Some(point) = block.filesystem.as_ref().and_then(|p| p.first()) else { return Ok(()) };
        match self.call(&block.path, FILESYSTEM, "Unmount", vec![]) {
            Ok(_) => Ok(()),
            Err(e) if is(&e, "NotMounted") => Ok(()),
            Err(e) => Err(error_of(e, Some(point), false)),
        }
    }

    /// An encrypted block locked (not unlocked: nothing done).
    fn lock(&mut self, encrypted: &str) -> Result<(), StorageVolumeError> {
        match self.call(encrypted, ENCRYPTED, "Lock", vec![]) {
            Ok(_) => Ok(()),
            Err(e) if is(&e, "NotUnlocked") => Ok(()),
            Err(e) => Err(error_of(e, None, false)),
        }
    }

    /// `volume` unmounted; a cleartext one's encrypted block locked after it (as GIO does: the key isn't left open).
    pub fn unmount(&mut self, volume: &StorageVolume) -> Result<(), StorageVolumeError> {
        let (objects, block) = self.find(volume)?;
        let block = objects.cleartext_of(&block).cloned().unwrap_or(block);
        if block.filesystem.is_none() {
            return Err(StorageVolumeError::NotSupported(format!("{} has no file system to unmount", block.device)));
        }
        self.unmount_block(&block)?;
        if objects.block(&block.crypto_backing).is_some() {
            self.lock(&block.crypto_backing)?;
        }
        Ok(())
    }

    /// `volume`'s drive made safe to take out: each of its file systems unmounted (a cleartext one's first), each
    /// encrypted block locked, then its medium ejected and the drive powered off, as it can.
    pub fn eject(&mut self, volume: &StorageVolume) -> Result<(), StorageVolumeError> {
        let (objects, block) = self.find(volume)?;
        let Some(drive) = objects.drive_of(&block).cloned() else {
            return Err(StorageVolumeError::NotSupported(format!("{} is on no drive to eject", block.device)));
        };
        if !objects.ejectable(&drive) {
            let why = "its drive neither ejects nor powers off, or holds the system's file systems";
            return Err(StorageVolumeError::NotSupported(why.into()));
        }
        let on_drive: Vec<Block> = objects.blocks.iter().filter(|b| b.drive == drive.path).cloned().collect();
        for b in &on_drive {
            if let Some(clear) = objects.cleartext_of(b).cloned() {
                self.unmount_block(&clear)?;
                self.lock(&b.path)?;
            }
            self.unmount_block(b)?;
        }
        if drive.ejectable {
            match self.call(&drive.path, DRIVE, "Eject", vec![]) {
                Ok(_) => {}
                // (a drive that powers off is safe to take out without)
                Err(_) if drive.can_power_off => {}
                Err(e) => return Err(error_of(e, None, false)),
            }
        }
        if drive.can_power_off {
            self.call(&drive.path, DRIVE, "PowerOff", vec![]).map_err(|e| error_of(e, None, false))?;
        }
        Ok(())
    }

    /// `volume` unlocked with `passphrase`: its cleartext volume.
    pub fn unlock(&mut self, volume: &StorageVolume, passphrase: &str) -> Result<StorageVolume, StorageVolumeError> {
        let (objects, block) = self.find(volume)?;
        let Some(clear) = block.cleartext.clone() else {
            return Err(StorageVolumeError::NotSupported(format!("{} isn't encrypted", block.device)));
        };
        let clear = if clear != "/" {
            clear
        } else {
            let body = self
                .call(&block.path, ENCRYPTED, "Unlock", vec![Value::str(passphrase)])
                .map_err(|e| error_of(e, None, true))?;
            body.first().and_then(Value::as_str).unwrap_or_default().to_string()
        };
        // (its cleartext's volume, as it is listed)
        let objects = if objects.block(&clear).is_some() { objects } else { self.objects()? };
        let b = objects.block(&clear).ok_or(StorageVolumeError::NotFound)?;
        let mut v = objects.volume_of(b);
        if let Some(dir) = b.filesystem.as_ref().and_then(|p| p.first()) {
            v.directory = Some(dir.clone());
            v.state = StorageVolumeState::Mounted;
            v.actions = vec![StorageVolumeAction::Unmount];
        }
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlatformStorageVolumes;
    use crate::linux::LinuxVolumes;
    use kompoz_platform_sys::linux::dbus::MessageType;
    use kompoz_platform_sys::linux::dbus::testing::{TIMEOUT, TestBus, wait_for};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, mpsc};

    const BLOCKS: &str = "/org/freedesktop/UDisks2/block_devices";
    const DRIVES: &str = "/org/freedesktop/UDisks2/drives";

    /// A block of the test's UDisks2.
    #[derive(Clone, Default)]
    struct FakeBlock {
        name: &'static str,
        uuid: &'static str,
        label: &'static str,
        id_type: &'static str,
        drive: &'static str,
        backing: &'static str,
        system: bool,
        filesystem: Option<Vec<String>>,
        /// Encrypted: its cleartext's name ("": locked).
        cleartext: Option<&'static str>,
    }

    #[derive(Clone, Default)]
    struct FakeDrive {
        name: &'static str,
        removable: bool,
        ejectable: bool,
        power_off: bool,
        bus: &'static str,
        media: &'static str,
    }

    fn path(dir: &str, name: &str) -> String {
        if name.is_empty() { "/".into() } else { format!("{dir}/{name}") }
    }

    fn props(entries: Vec<(&str, Value)>) -> Value {
        let entries = entries.into_iter().map(|(k, v)| (Value::str(k), Value::variant(v))).collect();
        Value::dict(Type::String, Type::Variant, entries)
    }

    fn byte_string(s: &str) -> Value {
        Value::array(Type::Byte, s.bytes().chain([0]).map(Value::Byte).collect())
    }

    fn byte_strings(list: &[String]) -> Value {
        Value::array(Type::Array(Box::new(Type::Byte)), list.iter().map(|s| byte_string(s)).collect())
    }

    fn props_type() -> Type {
        Type::Array(Box::new(Type::DictEntry(Box::new(Type::String), Box::new(Type::Variant))))
    }

    fn interfaces(list: Vec<(&str, Value)>) -> Value {
        let list = list.into_iter().map(|(i, p)| (Value::str(i), p)).collect();
        Value::dict(Type::String, props_type(), list)
    }

    fn block_value(b: &FakeBlock) -> Value {
        let usage = if b.filesystem.is_some() {
            "filesystem"
        } else if b.cleartext.is_some() {
            "crypto"
        } else {
            ""
        };
        let mut list = vec![(
            BLOCK,
            props(vec![
                ("Device", byte_string(&format!("/dev/{}", b.name))),
                ("PreferredDevice", byte_string(&format!("/dev/{}", b.name))),
                ("Symlinks", byte_strings(&[])),
                ("IdUUID", Value::str(b.uuid)),
                ("IdLabel", Value::str(b.label)),
                ("IdType", Value::str(b.id_type)),
                ("IdUsage", Value::str(usage)),
                ("Size", Value::Uint64(16_000_000_000)),
                ("Drive", Value::path(path(DRIVES, b.drive))),
                ("CryptoBackingDevice", Value::path(path(BLOCKS, b.backing))),
                ("HintIgnore", Value::Boolean(false)),
                ("HintSystem", Value::Boolean(b.system)),
                ("HintName", Value::str("")),
            ]),
        )];
        if let Some(points) = &b.filesystem {
            list.push((FILESYSTEM, props(vec![("MountPoints", byte_strings(points))])));
        }
        if let Some(c) = b.cleartext {
            list.push((ENCRYPTED, props(vec![("CleartextDevice", Value::path(path(BLOCKS, c)))])));
        }
        interfaces(list)
    }

    fn drive_value(d: &FakeDrive) -> Value {
        let p = props(vec![
            ("Removable", Value::Boolean(d.removable)),
            ("MediaRemovable", Value::Boolean(d.removable)),
            ("Ejectable", Value::Boolean(d.ejectable)),
            ("CanPowerOff", Value::Boolean(d.power_off)),
            ("Optical", Value::Boolean(false)),
            ("ConnectionBus", Value::str(d.bus)),
            ("Media", Value::str(d.media)),
        ]);
        interfaces(vec![(DRIVE, p)])
    }

    /// `GetManagedObjects`' reply of these blocks and drives.
    fn managed(blocks: &[FakeBlock], drives: &[FakeDrive]) -> Value {
        let mut objects: Vec<(Value, Value)> =
            blocks.iter().map(|b| (Value::path(path(BLOCKS, b.name)), block_value(b))).collect();
        objects.extend(drives.iter().map(|d| (Value::path(path(DRIVES, d.name)), drive_value(d))));
        let per_object = Type::Array(Box::new(Type::DictEntry(Box::new(Type::String), Box::new(props_type()))));
        Value::dict(Type::ObjectPath, per_object, objects)
    }

    fn fs(points: &[&str]) -> Option<Vec<String>> {
        Some(points.iter().map(|p| p.to_string()).collect())
    }

    /// A machine: its system disk (the root mounted, a system partition not), a USB stick (a file system mounted,
    /// one not, a LUKS volume locked) and a card in a USB reader (unlocked and mounted).
    fn machine(stick_mount: &str) -> (Vec<FakeBlock>, Vec<FakeDrive>) {
        let block =
            |name, uuid, label, id_type, drive| FakeBlock { name, uuid, label, id_type, drive, ..Default::default() };
        let blocks = vec![
            FakeBlock { system: true, filesystem: fs(&["/"]), ..block("nvme0n1p2", "root-uuid", "", "ext4", "nvme") },
            FakeBlock { system: true, filesystem: fs(&[]), ..block("nvme0n1p3", "spare", "", "ext4", "nvme") },
            FakeBlock { filesystem: fs(&[stick_mount]), ..block("sdb1", "AB12-CD34", "STICK", "vfat", "stick") },
            FakeBlock { filesystem: fs(&[]), ..block("sdb2", "data-uuid", "DATA", "ext4", "stick") },
            FakeBlock { cleartext: Some(""), ..block("sdb3", "luks-uuid", "", "crypto_LUKS", "stick") },
            FakeBlock { cleartext: Some("dm_2d1"), ..block("mmcblk0p1", "card-luks", "", "crypto_LUKS", "card") },
            FakeBlock {
                backing: "mmcblk0p1",
                filesystem: fs(&["/run/media/u/CARD"]),
                ..block("dm_2d1", "card-fs", "CARD", "ext4", "")
            },
        ];
        let drives = vec![
            FakeDrive { name: "nvme", power_off: true, ..Default::default() },
            FakeDrive { name: "stick", removable: true, ejectable: true, power_off: true, bus: "usb", media: "thumb" },
            FakeDrive {
                name: "card",
                removable: true,
                ejectable: true,
                bus: "usb",
                media: "flash_sd",
                ..Default::default()
            },
        ];
        (blocks, drives)
    }

    fn mounted(id: &str, dir: &str, primary: bool) -> StorageVolume {
        StorageVolume {
            id: id.into(),
            uuid: Some(id.into()),
            directory: Some(dir.into()),
            is_primary: primary,
            ..Default::default()
        }
    }

    #[test]
    fn udisks_s_objects_say_what_can_be_done() {
        use StorageVolumeAction::*;
        let (blocks, drives) = machine("/run/media/u/STICK");
        let objects = parse_objects(&managed(&blocks, &drives));
        assert_eq!(objects.blocks.len(), 7);
        assert_eq!(objects.blocks[2].device, "/dev/sdb1");
        assert_eq!(objects.blocks[4].cleartext.as_deref(), Some("/"));
        let card = objects.drive_of(&objects.blocks[6]).map(|d| d.path.as_str());
        assert_eq!(card, Some("/org/freedesktop/UDisks2/drives/card"));
        let mut volumes = vec![
            mounted("root-uuid", "/", true),
            mounted("card-fs", "/run/media/u/CARD", false),
            mounted("AB12-CD34", "/run/media/u/STICK", false),
        ];
        merge(&mut volumes, &objects);
        let seen: Vec<(&str, StorageVolumeState, &[StorageVolumeAction])> =
            volumes.iter().map(|v| (v.id.as_str(), v.state, &v.actions[..])).collect();
        assert_eq!(
            seen,
            [
                ("root-uuid", StorageVolumeState::Mounted, &[][..]),
                ("card-fs", StorageVolumeState::Mounted, &[Unmount, Eject][..]),
                ("AB12-CD34", StorageVolumeState::Mounted, &[Unmount, Eject][..]),
                ("luks-uuid", StorageVolumeState::Locked, &[Unlock, Eject][..]),
                ("data-uuid", StorageVolumeState::Unmounted, &[Mount, Eject][..]),
            ]
        );
        let locked = &volumes[3];
        assert_eq!(
            (locked.description.as_str(), locked.kind, locked.is_removable, locked.file_system.as_str()),
            ("16.0 GB Encrypted", StorageVolumeKind::Usb, true, "crypto_LUKS")
        );
        assert_eq!((volumes[4].description.as_str(), volumes[4].directory.clone()), ("DATA", None));
        assert_eq!(objects.kind(&objects.blocks[6]), (StorageVolumeKind::SdCard, true));
        // (a drive that would power off, holding the root: the system's, not ejected)
        let nvme = Drive { can_power_off: true, ..objects.drives[0].clone() };
        assert!(!objects.ejectable(&nvme) && objects.ejectable(&objects.drives[1]));
        assert_eq!(size_text(999), "999 bytes");
        assert_eq!(size_text(1_500_000), "1.5 MB");
    }

    #[test]
    fn udisks_errors_are_told_apart() {
        let remote = |name: &str, message: &str| dbus::Error::Remote { name: name.into(), message: message.into() };
        let u = |short: &str| format!("org.freedesktop.UDisks2.Error.{short}");
        let of = |name: &str, message: &str, unlocking| error_of(remote(name, message), None, unlocking);
        assert_eq!(of(&u("DeviceBusy"), "busy", false), StorageVolumeError::Busy(vec![]));
        assert_eq!(of(&u("Failed"), "umount: /x: target is busy.", false), StorageVolumeError::Busy(vec![]));
        assert_eq!(of(&u("NotAuthorizedCanObtain"), "no", false), StorageVolumeError::NotAuthorized("no".into()));
        assert_eq!(of(&u("NotAuthorizedDismissed"), "", false), StorageVolumeError::Cancelled);
        let wrong = "Failed to activate device: Incorrect passphrase.";
        assert_eq!(of(&u("Failed"), wrong, true), StorageVolumeError::WrongPassphrase);
        assert_eq!(of(&u("Failed"), wrong, false), StorageVolumeError::Failed(wrong.into()));
        let unknown = of("org.freedesktop.DBus.Error.ServiceUnknown", "x", false);
        assert!(matches!(unknown, StorageVolumeError::NotSupported(_)));
        assert!(matches!(error_of(dbus::Error::Timeout, None, false), StorageVolumeError::Failed(_)));
    }

    /// A call the test's UDisks2 was made: its object's name, its member, whether it allowed the user's
    /// authentication (the message's flag and the option).
    type Call = (String, String, bool);

    /// The test's UDisks2 on `bus`: `blocks` and `drives`, changed by the calls as UDisks2 would; `busy` the mount
    /// point in use (the first time it is unmounted); each call told to `calls`, a signal sent after it.
    fn serve(
        bus: &TestBus,
        machine: (Vec<FakeBlock>, Vec<FakeDrive>),
        mut busy: Option<String>,
        calls: mpsc::Sender<Call>,
        stop: Arc<AtomicBool>,
    ) -> std::thread::JoinHandle<()> {
        let mut b = bus.connect();
        assert_eq!(b.request_name(UDISKS, 4).unwrap(), 1);
        std::thread::spawn(move || {
            let state = Mutex::new(machine);
            while !stop.load(Ordering::SeqCst) {
                let Some(m) = b.read(Some(Duration::from_millis(20)), None).unwrap() else { continue };
                if m.kind != MessageType::MethodCall || b.answer_peer(&m).unwrap() {
                    continue;
                }
                let member = m.member.clone().unwrap_or_default();
                if member == "GetManagedObjects" {
                    let (blocks, drives) = &*state.lock().unwrap();
                    b.reply(&m, vec![managed(blocks, drives)]).unwrap();
                    continue;
                }
                let object = m.path.clone().unwrap_or_default();
                let name = object.rsplit('/').next().unwrap_or_default().to_string();
                let options = m.body.last().cloned().unwrap_or(Value::empty_properties());
                let no_interaction = options.get("auth.no_user_interaction").map(Value::unwrap_variants);
                let interactive =
                    m.flags & ALLOW_INTERACTIVE_AUTHORIZATION != 0 && no_interaction == Some(&Value::Boolean(false));
                calls.send((name.clone(), member.clone(), interactive)).unwrap();
                let (blocks, _) = &mut *state.lock().unwrap();
                let error = |b: &mut Connection, short: &str, text: &str| {
                    b.reply_error(&m, &format!("org.freedesktop.UDisks2.Error.{short}"), text).unwrap()
                };
                let i = blocks.iter().position(|x| x.name == name);
                match (member.as_str(), i) {
                    ("Mount", Some(i)) if blocks[i].label == "NOPE" => {
                        error(&mut b, "NotAuthorizedDismissed", "dismissed")
                    }
                    ("Mount", Some(i)) if blocks[i].label == "DENY" => error(&mut b, "NotAuthorized", "not allowed"),
                    ("Mount", Some(i)) => {
                        let point = format!("/run/media/u/{}", blocks[i].label);
                        blocks[i].filesystem = Some(vec![point.clone()]);
                        b.reply(&m, vec![Value::str(point)]).unwrap();
                    }
                    // (busy once)
                    ("Unmount", Some(i))
                        if busy
                            .as_ref()
                            .is_some_and(|d| blocks[i].filesystem.as_ref().is_some_and(|p| p.contains(d))) =>
                    {
                        busy = None;
                        error(&mut b, "DeviceBusy", "Error unmounting: target is busy")
                    }
                    ("Unmount", Some(i)) => {
                        blocks[i].filesystem = Some(vec![]);
                        b.reply(&m, vec![]).unwrap();
                    }
                    ("Unlock", Some(_)) if m.arg(0).and_then(Value::as_str) != Some("right") => {
                        error(&mut b, "Failed", "Error unlocking: Failed to activate device: Incorrect passphrase.")
                    }
                    ("Unlock", Some(i)) => {
                        blocks[i].cleartext = Some("dm_2d0");
                        let backing = blocks[i].name;
                        blocks.push(FakeBlock {
                            name: "dm_2d0",
                            uuid: "inner-fs",
                            label: "SECRET",
                            id_type: "ext4",
                            backing,
                            filesystem: fs(&[]),
                            ..Default::default()
                        });
                        b.reply(&m, vec![Value::path(path(BLOCKS, "dm_2d0"))]).unwrap();
                    }
                    ("Lock", Some(i)) => {
                        let clear = blocks[i].cleartext.replace("").unwrap_or_default();
                        blocks.retain(|x| x.name != clear);
                        b.reply(&m, vec![]).unwrap();
                    }
                    ("Eject" | "PowerOff", _) => b.reply(&m, vec![]).unwrap(),
                    _ => b.reply_error(&m, "org.freedesktop.DBus.Error.UnknownMethod", "no").unwrap(),
                }
                let changed = Message::signal(&object, "org.freedesktop.DBus.Properties", "PropertiesChanged")
                    .with_body(vec![Value::str(BLOCK), Value::empty_properties(), Value::array(Type::String, vec![])]);
                b.send(&changed).unwrap();
            }
        })
    }

    fn find(list: &[StorageVolume], id: &str) -> StorageVolume {
        list.iter().find(|v| v.id == id).cloned().unwrap_or_else(|| panic!("{id}: {list:?}"))
    }

    #[test]
    fn udisks_does_what_is_asked() {
        let Some(bus) = TestBus::start() else { return };
        // (a folder a child process works in: the stick's mount point, busy)
        let busy = std::env::temp_dir().join(format!("kompoz-udisks-{}", std::process::id()));
        std::fs::create_dir_all(&busy).unwrap();
        let busy_point = busy.to_string_lossy().into_owned();
        let mut child = std::process::Command::new("sleep").arg("30").current_dir(&busy).spawn().unwrap();
        let (mut blocks, drives) = machine(&busy_point);
        for (name, label) in [("sdc1", "NOPE"), ("sdc2", "DENY")] {
            let (uuid, filesystem) = (label, fs(&[]));
            blocks.push(FakeBlock {
                name,
                uuid,
                label,
                id_type: "vfat",
                drive: "stick",
                filesystem,
                ..Default::default()
            });
        }
        let (sent, calls) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let server = serve(&bus, (blocks, drives), Some(busy_point.clone()), sent, stop.clone());
        let volumes = LinuxVolumes { bus: bus.address.clone() };
        let told = Arc::new(AtomicUsize::new(0));
        let t = told.clone();
        let watch = volumes.watch(Arc::new(move || {
            t.fetch_add(1, Ordering::SeqCst);
        }));
        let call = || calls.recv_timeout(TIMEOUT).unwrap();
        let called = |name: &str, member: &str| (name.to_string(), member.to_string(), true);
        assert!(volumes.supports(StorageVolumeAction::Mount));
        let listed = volumes.volumes();
        let data = find(&listed, "data-uuid");
        assert_eq!((data.state, data.can(StorageVolumeAction::Mount)), (StorageVolumeState::Unmounted, true));

        // Mounted, the user's authentication allowed; already mounted, where it is.
        assert_eq!(volumes.mount(&data).as_deref(), Ok("/run/media/u/DATA"));
        assert_eq!(call(), called("sdb2", "Mount"));
        assert_eq!(volumes.mount(&data).as_deref(), Ok("/run/media/u/DATA"));
        // (UDisks2's signal heard)
        assert!(wait_for(TIMEOUT, || told.load(Ordering::SeqCst) > 0));
        // The prompt dismissed, the policy saying no; a locked volume.
        assert_eq!(volumes.mount(&find(&listed, "NOPE")), Err(StorageVolumeError::Cancelled));
        assert_eq!(volumes.mount(&find(&listed, "DENY")), Err(StorageVolumeError::NotAuthorized("not allowed".into())));
        let luks = find(&listed, "luks-uuid");
        assert_eq!(volumes.mount(&luks), Err(StorageVolumeError::Locked));
        assert_eq!((call(), call()), (called("sdc1", "Mount"), called("sdc2", "Mount")));

        // Busy, with who keeps it so; unmounted.
        let stick = mounted("AB12-CD34", &busy_point, false);
        match volumes.unmount(&stick) {
            Err(StorageVolumeError::Busy(p)) => {
                assert!(p.iter().any(|p| p.pid == child.id() && p.name == "sleep"), "{p:?}")
            }
            r => panic!("{r:?}"),
        }
        assert_eq!(call(), called("sdb1", "Unmount"));
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(&busy);
        assert_eq!(volumes.unmount(&mounted("data-uuid", "/run/media/u/DATA", false)), Ok(()));
        assert_eq!(call(), called("sdb2", "Unmount"));

        // Unlocked: a wrong passphrase, the right one; what it opens mounted.
        assert_eq!(volumes.unlock(&luks, "wrong"), Err(StorageVolumeError::WrongPassphrase));
        assert_eq!(call(), called("sdb3", "Unlock"));
        let inner = volumes.unlock(&luks, "right").unwrap();
        assert_eq!(call(), called("sdb3", "Unlock"));
        let seen = (inner.id.as_str(), inner.state, inner.description.as_str(), inner.kind);
        assert_eq!(seen, ("inner-fs", StorageVolumeState::Unmounted, "SECRET", StorageVolumeKind::Usb));
        assert_eq!(inner.actions, [StorageVolumeAction::Mount, StorageVolumeAction::Eject]);
        assert_eq!(volumes.mount(&inner).as_deref(), Ok("/run/media/u/SECRET"));
        assert_eq!(call(), called("dm_2d0", "Mount"));

        // The card's cleartext unmounted, then locked; its drive ejected (it doesn't power off).
        assert_eq!(volumes.unmount(&mounted("card-fs", "/run/media/u/CARD", false)), Ok(()));
        assert_eq!((call(), call()), (called("dm_2d1", "Unmount"), called("mmcblk0p1", "Lock")));
        assert_eq!(volumes.eject(&find(&volumes.volumes(), "card-luks")), Ok(()));
        assert_eq!(call(), called("card", "Eject"));

        // The stick made safe: each of its file systems unmounted (a cleartext one's before it is locked), its
        // medium ejected, the drive powered off.
        assert_eq!(volumes.eject(&data), Ok(()));
        let mut done = Vec::new();
        while let Ok((name, member, interactive)) = calls.recv_timeout(Duration::from_millis(300)) {
            assert!(interactive);
            done.push(format!("{name} {member}"));
        }
        let expected = ["sdb1 Unmount", "dm_2d0 Unmount", "sdb3 Lock", "stick Eject", "stick PowerOff"];
        assert_eq!(done, expected);
        // (the system's disk can't be; a volume that isn't there)
        let root = volumes.eject(&mounted("root-uuid", "/", true));
        assert!(matches!(root, Err(StorageVolumeError::NotSupported(_))), "{root:?}");
        let gone = StorageVolume { id: "gone".into(), ..Default::default() };
        assert_eq!(volumes.mount(&gone), Err(StorageVolumeError::NotFound));
        drop(watch);
        stop.store(true, Ordering::SeqCst);
        server.join().unwrap();
        // Without UDisks2: nothing is supported.
        drop(bus);
        assert!(!volumes.supports(StorageVolumeAction::Mount));
        assert!(matches!(volumes.mount(&data), Err(StorageVolumeError::NotSupported(_))));
    }
}
