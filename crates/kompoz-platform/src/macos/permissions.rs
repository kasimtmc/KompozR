//! (stage 19) macOS's all files access: Full Disk Access (the privacy setting a file manager needs to see every
//! folder), the permissions' `MANAGE_EXTERNAL_STORAGE` on macOS. Granted where a file only it lets the app read can be
//! read (the system's privacy database); asked for by opening its pane of the System Settings, the answer read again
//! as the app is resumed (the user comes back to it). (stage 20: the run-time permissions are the core's; the storage
//! volumes, kompoz-storage-volumes', were beside it until then.)

use kompoz_ui::permissions::{ManifestPermission, PermissionAnswer, PermissionStatus, PlatformPermissions};
use std::sync::Arc;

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

/// Full Disk Access as the process's all files access (set as the platform starts).
pub fn install() {
    kompoz_ui::permissions::set_permissions_backend(Some(Arc::new(MacPermissions)));
}
