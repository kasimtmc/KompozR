//! The installs, one [`Installer`] for each kind that updates itself: what the manager hands a verified download
//! to, after which the new version is in place ([`Installed::Restart`]: the state `RestartRequired`, never a restart
//! by itself) or the system replaces the process (Android's PackageInstaller). [`installer_for`] says which a copy
//! has; a kind without one isn't installed by the updater (its card offers the release page).
//!
//! Each kind's install is its own module here (Linux's in `linux`: `appimage`, `packages`, `tar`, `flatpak`;
//! `windows`, `macos`; Android's in the library's Android module), added to [`installer_for`].

// (the seams the installs fill: unused until the first is added)
#![allow(dead_code)]

use crate::config::AppUpdateConfig;
use crate::kind::Detected;
use crate::restart::Restart;
use crate::state::{AppUpdateInfo, AppUpdateState, UpdateError};
use kompoz_http::LocalBoxFuture;
use std::path::PathBuf;
use std::rc::Rc;

#[cfg(target_os = "linux")]
pub(crate) mod linux;

/// What an install is given.
pub(crate) struct InstallJob {
    /// The verified file (none for an install that fetches the update itself: [`Installer::uses_asset`]).
    pub file: Option<PathBuf>,
    /// The release.
    pub info: AppUpdateInfo,
    /// How the copy was installed, and where it is.
    pub detected: Detected,
    pub config: AppUpdateConfig,
    /// A folder of the updater's own, the user's only, to unpack or stage in (the updates' folder).
    pub staging: PathBuf,
    /// The arguments the app was started with (the restart's).
    pub args: Vec<std::ffi::OsString>,
}

/// What an install says while it runs (on the UI thread): the states it passes through.
#[derive(Clone)]
pub(crate) struct InstallEvents {
    pub(crate) set: Rc<dyn Fn(AppUpdateState)>,
}

impl InstallEvents {
    /// The state from now on (`RequiresPermission`, `PendingUserAction` …).
    pub fn set(&self, state: AppUpdateState) {
        (self.set)(state)
    }
}

/// How an install ended well.
pub(crate) enum Installed {
    /// The new version is in place: the app restarts into it when it decides (`restart()`).
    Restart(Restart),
    /// The system replaces the process itself (Android): nothing more to do.
    BySystem,
}

/// One kind's install.
pub(crate) trait Installer {
    /// Whether the release's file for the kind is downloaded and verified first (true); an install that fetches
    /// the update itself (the Flatpak portal, from the app's remote) says false.
    fn uses_asset(&self, detected: &Detected) -> bool {
        let _ = detected;
        true
    }

    /// The install of `job`: on the UI thread, its heavy steps (unpacking, a privileged command) on the coroutines'
    /// workers; its passing states told through `events`.
    fn install(
        &self,
        job: InstallJob,
        events: InstallEvents,
    ) -> LocalBoxFuture<'static, Result<Installed, UpdateError>>;

    /// What an earlier update left (a swapped-out old version, a staging folder) removed, as the manager starts:
    /// quickly, or handed to a worker.
    fn clean_up(&self, detected: &Detected) {
        let _ = detected;
    }
}

/// The install of a copy of `detected`'s kind; none where the updater doesn't install it (a store's, a cargo
/// build's, a hand copy's — and a kind whose install this build doesn't have).
pub(crate) fn installer_for(detected: &Detected) -> Option<Rc<dyn Installer>> {
    #[cfg(target_os = "linux")]
    if let Some(installer) = linux::installer_for(detected) {
        return Some(installer);
    }
    let _ = detected;
    None
}
