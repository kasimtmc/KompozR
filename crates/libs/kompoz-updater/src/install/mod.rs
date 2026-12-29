//! The installs, one [`Installer`] for each kind that updates itself: what the manager hands a verified download
//! to, after which the new version is in place ([`Installed::Restart`]: the state `RestartRequired`, never a restart
//! by itself) or the system replaces the process (Android's PackageInstaller). [`installer_for`] says which a copy
//! has; a kind without one isn't installed by the updater (its card offers the release page).
//!
//! Each kind's install is its own module here (Linux's in `linux`: `appimage`, `packages`, `tar`, `flatpak`;
//! `windows`, `macos`; Android's in `android`, over the library's Android module), added to [`installer_for`]. A
//! copy whose updates are another's (a store's, on Android) has no install: [`hand_off`] opens its store instead of
//! the release page.

// (the seams the installs fill: unused until the first is added)
#![allow(dead_code)]

use crate::config::AppUpdateConfig;
use crate::kind::Detected;
use crate::restart::Restart;
use crate::state::{AppUpdateInfo, AppUpdateState, UpdateError};
use kompoz_http::LocalBoxFuture;
use std::path::PathBuf;
use std::rc::Rc;

// (its logic on every host, for the tests; its Java side on Android only)
pub(crate) mod android;
#[cfg(target_os = "linux")]
pub(crate) mod linux;
// (their logic on every host, for the tests; registered on their own platform only)
#[cfg(any(target_os = "macos", test))]
pub(crate) mod macos;
#[cfg(any(windows, test))]
pub(crate) mod windows;

/// What an install is given.
pub(crate) struct InstallJob {
    /// The verified file (none for an install that fetches the update itself: [`Installer::uses_asset`]).
    pub file: Option<PathBuf>,
    /// Its SHA-256, as the release's verified SHA256SUMS has it (what a privileged step checks its own copy
    /// against: the file is in a folder the user can write).
    pub sha256: Option<[u8; 32]>,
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
    /// The update handed to the system's software center, which installs it (a Flatpak bundle): the state
    /// `InstallingBySystem` until the app quits; the new version is its next start.
    HandedToSystem,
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
    #[cfg(target_os = "android")]
    if let Some(installer) = android::installer_for(detected) {
        return Some(installer);
    }
    #[cfg(windows)]
    if detected.kind == crate::kind::InstallKind::WindowsZip {
        return Some(Rc::new(windows::WindowsZip::system()));
    }
    #[cfg(target_os = "macos")]
    if detected.kind == crate::kind::InstallKind::MacosApp {
        return Some(Rc::new(macos::MacosApp::system()));
    }
    // (a packaged Windows copy, `store:msix`, is the system's to update: its store or App Installer)
    let _ = detected;
    None
}

/// Where `detected`'s updates are another's (an Android store's: Play, F-Droid …), that one's page of the app opened
/// in its place: true where it was (the release page isn't opened then).
pub(crate) fn hand_off(detected: &Detected) -> bool {
    #[cfg(target_os = "android")]
    if let Some(side) = android::java::side() {
        return android::hand_off(&*side, detected);
    }
    let _ = detected;
    false
}

/// The installs' tests' own helpers, every platform's.
#[cfg(test)]
pub(crate) mod tests {
    use crate::kind::Detected;
    use std::future::Future;
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::sync::Arc;
    use std::task::{Context, Poll, Wake, Waker};

    /// An install of Raf 0.2.0 (the Cargo package `raf`) over 0.1.0 for `detected`, its file `file`, staged in
    /// `staging`, started with `--open "a b"`.
    pub(crate) fn job(detected: Detected, file: Option<PathBuf>, staging: PathBuf) -> crate::install::InstallJob {
        use crate::state::{AppUpdateInfo, UpdateAvailability};
        crate::install::InstallJob {
            file,
            sha256: None,
            info: AppUpdateInfo {
                update_availability: UpdateAvailability::UpdateAvailable,
                available_version: "0.2.0".into(),
                tag: "v0.2.0".into(),
                prerelease: false,
                published_at: String::new(),
                release_notes: String::new(),
                release_page: "https://github.com/kasimtmc/Raf/releases/tag/v0.2.0".into(),
                assets: Vec::new(),
                install_assets: Vec::new(),
                total_bytes_to_download: 0,
            },
            detected,
            config: crate::AppUpdateConfig {
                repository: "kasimtmc/Raf".into(),
                current_version: "0.1.0".into(),
                package: "raf".into(),
                app_name: "Raf".into(),
                ..Default::default()
            },
            staging,
            args: vec!["--open".into(), "a b".into()],
        }
    }

    /// An install's events, the states told kept.
    pub(crate) fn events() -> (crate::install::InstallEvents, Rc<std::cell::RefCell<Vec<crate::AppUpdateState>>>) {
        let told: Rc<std::cell::RefCell<Vec<crate::AppUpdateState>>> = Rc::default();
        let keep = told.clone();
        (crate::install::InstallEvents { set: Rc::new(move |s| keep.borrow_mut().push(s)) }, told)
    }

    struct Thread(std::thread::Thread);

    impl Wake for Thread {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    /// `future` run to its end on this thread (an install's future: its steps on the coroutines' workers).
    pub(crate) fn block_on<T>(future: impl Future<Output = T>) -> T {
        let waker = Waker::from(Arc::new(Thread(std::thread::current())));
        let mut cx = Context::from_waker(&waker);
        let mut future = std::pin::pin!(future);
        loop {
            if let Poll::Ready(v) = future.as_mut().poll(&mut cx) {
                return v;
            }
            std::thread::park_timeout(std::time::Duration::from_millis(50));
        }
    }
}
