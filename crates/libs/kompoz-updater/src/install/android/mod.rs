//! The Android install (updater.md section 6.1): the verified APK handed to the system's PackageInstaller through
//! kompoz-package-installer (the library the updater shares with kompoz-apk: its `KompozPackageInstaller`, the
//! permission's page, the session, the receiver):
//!
//! 1. "Install unknown apps" not allowed for the app: the system's page for it opened, the state
//!    `RequiresPermission`; as the app's activity resumes the permission is looked at again, and the install goes on
//!    (`Installing`) or ends ([`UpdateError::NotAuthorized`]).
//! 2. A session of the app's own package, on Android 12+ no user action asked where the app is its own installer of
//!    record (this library's module declares `UPDATE_PACKAGES_WITHOUT_USER_ACTION`), the APK written into it,
//!    committed.
//! 3. Its statuses: the system's confirmation to show (`PendingUserAction`), success (the system replaces the
//!    process: [`Installed::BySystem`]), or a failure (`Aborted`, `ConflictingSignature`, `Incompatible`, `Storage`,
//!    `Blocked`, `Invalid`, anything else `InstallFailed` with the system's message).
//!
//! A copy that a store installed (Play, F-Droid …: [`InstallKind::Store`], told by the installer of record) has no
//! install: its updates are that store's, whose page of the app [`hand_off`] opens in place of the release page
//! (`KompozUpdater`, [`java`]).
//!
//! Everything but the calls into Java is plain Rust over the installer's backend and [`AndroidSide`], tested on every
//! host with fake ones.

#[cfg(target_os = "android")]
pub(crate) mod java;

use crate::install::{InstallEvents, InstallJob, Installed, Installer};
use crate::kind::{Detected, InstallKind};
use crate::state::{AppUpdateState, UpdateError};
use kompoz_http::LocalBoxFuture;
use kompoz_package_installer::{InstallError, InstallOptions, InstallState, PackageInstallerBackend};
use std::rc::Rc;
use std::sync::Arc;

/// What KompozUpdater does besides the install (the calls into Java; a test's fake).
pub(crate) trait AndroidSide {
    /// The store `installer`'s page of the app opened (`market://details?id=<pkg>` in that store, else the store
    /// itself); false where neither could be.
    fn open_store(&self, installer: &str) -> bool;
}

/// The install of an APK copy through `backend` (none for another kind).
pub(crate) fn installer_with(
    backend: Arc<dyn PackageInstallerBackend>,
    detected: &Detected,
) -> Option<Rc<dyn Installer>> {
    matches!(detected.kind, InstallKind::Android).then(|| Rc::new(ApkInstaller { backend }) as Rc<dyn Installer>)
}

/// The install of an APK copy, through the package installer: none where its Android module isn't in the app (its
/// updates are the release page's then).
#[cfg(target_os = "android")]
pub(crate) fn installer_for(detected: &Detected) -> Option<Rc<dyn Installer>> {
    installer_with(kompoz_package_installer::package_installer_backend()?, detected)
}

/// A store's copy (`detected`'s kind [`InstallKind::Store`]): that store's page of the app opened. False for another
/// kind, or where the store couldn't be opened (the release page then).
pub(crate) fn hand_off(side: &dyn AndroidSide, detected: &Detected) -> bool {
    match &detected.kind {
        InstallKind::Store(installer) if !installer.is_empty() => side.open_store(installer),
        _ => false,
    }
}

/// The package installer's error as the updater's.
pub(crate) fn update_error(error: InstallError) -> UpdateError {
    match error {
        InstallError::NotAuthorized => UpdateError::NotAuthorized,
        InstallError::Aborted => UpdateError::Aborted,
        InstallError::ConflictingSignature => UpdateError::ConflictingSignature,
        InstallError::Incompatible => UpdateError::Incompatible,
        InstallError::Storage => UpdateError::Storage,
        InstallError::Blocked => UpdateError::Blocked,
        InstallError::Invalid => UpdateError::Invalid,
        InstallError::NotFound(_) => UpdateError::NoAsset,
        InstallError::Failed { code, message } => UpdateError::InstallFailed { code, message },
        InstallError::Unsupported => {
            UpdateError::InstallFailed { code: None, message: "the system's package installer isn't there".into() }
        }
    }
}

/// An APK copy's install: through PackageInstaller, the permission asked for first where the app hasn't it.
pub(crate) struct ApkInstaller {
    backend: Arc<dyn PackageInstallerBackend>,
}

impl Installer for ApkInstaller {
    fn install(
        &self,
        job: InstallJob,
        events: InstallEvents,
    ) -> LocalBoxFuture<'static, Result<Installed, UpdateError>> {
        let backend = self.backend.clone();
        Box::pin(async move {
            let apk = job.file.clone().ok_or(UpdateError::NoAsset)?;
            let info = job.info;
            // (the app's own package, updated without the system's confirmation where it is its own installer)
            let options = InstallOptions {
                package_name: Some(kompoz_platform_sys::system::app_id()),
                require_user_action: false,
            };
            let on_state = |state| {
                events.set(match state {
                    InstallState::RequiresPermission => AppUpdateState::RequiresPermission(info.clone()),
                    InstallState::Installing => AppUpdateState::Installing(info.clone()),
                    InstallState::PendingUserAction => AppUpdateState::PendingUserAction(info.clone()),
                })
            };
            kompoz_package_installer::install_package_with(backend, apk, options, on_state)
                .await
                .map_err(update_error)?;
            Ok(Installed::BySystem)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::tests::{block_on, events, job};
    use kompoz_package_installer::session::{
        Event, STATUS_FAILURE, STATUS_FAILURE_ABORTED, STATUS_FAILURE_CONFLICT, STATUS_PENDING_USER_ACTION,
        STATUS_SUCCESS, deliver,
    };
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    /// The system's installer as a test has it: whether the app may install, what each call answers and which events
    /// it tells (on another thread, as the system's broadcasts come on the main thread and the session's writer on its
    /// own), the calls made.
    #[derive(Default)]
    struct FakeInstaller {
        allowed: bool,
        /// The permission's answer as the activity resumes (none: the page couldn't be opened).
        answer: Option<bool>,
        /// The statuses the session tells (none: it couldn't be started).
        statuses: Option<Vec<(i32, &'static str)>>,
        calls: Mutex<Vec<String>>,
    }

    fn tell_later(id: i32, events: Vec<Event>) {
        std::thread::spawn(move || {
            for event in events {
                std::thread::sleep(std::time::Duration::from_millis(5));
                deliver(id, event);
            }
        });
    }

    impl PackageInstallerBackend for FakeInstaller {
        fn can_request_installs(&self) -> bool {
            self.calls.lock().unwrap().push("can_request_installs".into());
            self.allowed
        }

        fn ask_permission(&self, id: i32) -> bool {
            self.calls.lock().unwrap().push("ask_permission".into());
            let Some(answer) = self.answer else { return false };
            tell_later(id, vec![Event::Permission(answer)]);
            true
        }

        fn install(&self, id: i32, apk: &Path, options: &InstallOptions) -> bool {
            let confirm = if options.require_user_action { "confirmed" } else { "silent" };
            self.calls.lock().unwrap().push(format!("install {} {confirm}", apk.display()));
            let Some(statuses) = &self.statuses else { return false };
            tell_later(id, statuses.iter().map(|(s, m)| Event::Status(*s, m.to_string())).collect());
            true
        }
    }

    /// KompozUpdater's store page as a test has it.
    #[derive(Default)]
    struct FakeSide {
        store_opens: bool,
        calls: RefCell<Vec<String>>,
    }

    impl AndroidSide for FakeSide {
        fn open_store(&self, installer: &str) -> bool {
            self.calls.borrow_mut().push(format!("open_store {installer}"));
            self.store_opens
        }
    }

    /// The APK the updater downloaded (an install looks that it is there).
    fn apk_path() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kompoz-updater-android-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let apk = dir.join("raf-0.2.0-android-arm64.apk");
        std::fs::write(&apk, b"PK").unwrap();
        apk
    }

    fn apk_job() -> InstallJob {
        let detected = Detected { abis: vec!["arm64-v8a".into()], ..Detected::of(InstallKind::Android) };
        job(detected, Some(apk_path()), "".into())
    }

    fn run(fake: FakeInstaller) -> (Result<Installed, UpdateError>, Vec<AppUpdateState>, Vec<String>) {
        let fake = Arc::new(fake);
        let installer = installer_with(fake.clone(), &Detected::of(InstallKind::Android)).unwrap();
        let (events, told) = events();
        let result = block_on(installer.install(apk_job(), events));
        let told = told.borrow().clone();
        let calls = fake.calls.lock().unwrap().clone();
        (result, told, calls)
    }

    fn names(states: &[AppUpdateState]) -> Vec<&'static str> {
        states
            .iter()
            .map(|s| match s {
                AppUpdateState::RequiresPermission(_) => "RequiresPermission",
                AppUpdateState::Installing(_) => "Installing",
                AppUpdateState::PendingUserAction(_) => "PendingUserAction",
                _ => "other",
            })
            .collect()
    }

    fn install_call() -> String {
        format!("install {} silent", apk_path().display())
    }

    #[test]
    fn the_installers_errors_are_the_updaters() {
        for (error, update) in [
            (InstallError::NotAuthorized, UpdateError::NotAuthorized),
            (InstallError::Aborted, UpdateError::Aborted),
            (InstallError::ConflictingSignature, UpdateError::ConflictingSignature),
            (InstallError::Incompatible, UpdateError::Incompatible),
            (InstallError::Storage, UpdateError::Storage),
            (InstallError::Blocked, UpdateError::Blocked),
            (InstallError::Invalid, UpdateError::Invalid),
            (
                InstallError::Failed { code: Some(1), message: "m".into() },
                UpdateError::InstallFailed { code: Some(1), message: "m".into() },
            ),
        ] {
            assert_eq!(update_error(error.clone()), update, "{error:?}");
        }
    }

    #[test]
    fn allowed_the_install_confirmed_by_the_user() {
        let statuses = vec![(STATUS_PENDING_USER_ACTION, ""), (STATUS_SUCCESS, "")];
        let (result, told, calls) =
            run(FakeInstaller { allowed: true, statuses: Some(statuses), ..FakeInstaller::default() });
        assert!(matches!(result, Ok(Installed::BySystem)));
        assert_eq!(names(&told), ["PendingUserAction"]);
        assert_eq!(calls, ["can_request_installs".to_string(), install_call()]);
    }

    #[test]
    fn the_permission_asked_for_then_given() {
        let fake = FakeInstaller {
            answer: Some(true),
            statuses: Some(vec![(STATUS_SUCCESS, "")]),
            ..FakeInstaller::default()
        };
        let (result, told, calls) = run(fake);
        assert!(matches!(result, Ok(Installed::BySystem)));
        assert_eq!(names(&told), ["RequiresPermission", "Installing"]);
        assert_eq!(calls, ["can_request_installs".to_string(), "ask_permission".into(), install_call()]);
    }

    #[test]
    fn the_permission_refused_or_its_page_missing() {
        for answer in [Some(false), None] {
            let fake = FakeInstaller { answer, statuses: Some(vec![(STATUS_SUCCESS, "")]), ..FakeInstaller::default() };
            let (result, told, calls) = run(fake);
            assert_eq!(result.err(), Some(UpdateError::NotAuthorized), "{answer:?}");
            assert_eq!(names(&told), ["RequiresPermission"]);
            assert_eq!(calls, ["can_request_installs", "ask_permission"], "no install");
        }
    }

    #[test]
    fn the_systems_failures() {
        let statuses = vec![(STATUS_PENDING_USER_ACTION, ""), (STATUS_FAILURE_ABORTED, "")];
        let (result, told, _) =
            run(FakeInstaller { allowed: true, statuses: Some(statuses), ..FakeInstaller::default() });
        assert_eq!(result.err(), Some(UpdateError::Aborted), "the confirmation dismissed");
        assert_eq!(names(&told), ["PendingUserAction"]);
        let statuses = vec![(STATUS_FAILURE_CONFLICT, "INSTALL_FAILED_UPDATE_INCOMPATIBLE")];
        let (result, _, _) = run(FakeInstaller { allowed: true, statuses: Some(statuses), ..FakeInstaller::default() });
        assert_eq!(result.err(), Some(UpdateError::ConflictingSignature));
        let statuses = vec![(STATUS_FAILURE, "java.io.IOException: no space")];
        let (result, _, _) = run(FakeInstaller { allowed: true, statuses: Some(statuses), ..FakeInstaller::default() });
        assert_eq!(
            result.err(),
            Some(UpdateError::InstallFailed { code: Some(1), message: "java.io.IOException: no space".into() })
        );
        let (result, _, _) = run(FakeInstaller { allowed: true, statuses: None, ..FakeInstaller::default() });
        assert!(matches!(result, Err(UpdateError::InstallFailed { code: None, .. })), "not started");
    }

    #[test]
    fn no_file_no_install() {
        let fake = Arc::new(FakeInstaller { allowed: true, ..FakeInstaller::default() });
        let installer = installer_with(fake.clone(), &Detected::of(InstallKind::Android)).unwrap();
        let mut job = apk_job();
        job.file = None;
        assert_eq!(block_on(installer.install(job, events().0)).err(), Some(UpdateError::NoAsset));
        assert!(fake.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn only_an_apk_copy_has_the_install() {
        let fake: Arc<dyn PackageInstallerBackend> = Arc::new(FakeInstaller::default());
        assert!(installer_with(fake.clone(), &Detected::of(InstallKind::Android)).is_some());
        for kind in [InstallKind::Store("com.android.vending".into()), InstallKind::None, InstallKind::AppImage] {
            assert!(installer_with(fake.clone(), &Detected::of(kind)).is_none());
        }
    }

    #[test]
    fn a_stores_copy_is_handed_to_its_store() {
        let side = FakeSide { store_opens: true, ..FakeSide::default() };
        assert!(hand_off(&side, &Detected::of(InstallKind::Store("org.fdroid.fdroid".into()))));
        assert!(!hand_off(&side, &Detected::of(InstallKind::Android)));
        assert!(!hand_off(&side, &Detected::of(InstallKind::None)));
        assert_eq!(*side.calls.borrow(), ["open_store org.fdroid.fdroid"]);
        let closed = FakeSide::default();
        assert!(!hand_off(&closed, &Detected::of(InstallKind::Store("com.android.vending".into()))), "no store");
    }
}
