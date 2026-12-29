//! The Android install (updater.md section 6.1): the verified APK handed to the system's PackageInstaller through
//! `KompozUpdater` (a Kotlin object of the library's `android/` module, [`java`] its native side):
//!
//! 1. "Install unknown apps" not allowed for the app (`canRequestPackageInstalls()` false): the system's page for it
//!    opened (`ACTION_MANAGE_UNKNOWN_APP_SOURCES`, `package:<pkg>`), the state `RequiresPermission`; as the app's
//!    activity resumes the permission is looked at again, and the install goes on (`Installing`) or ends
//!    ([`UpdateError::NotAuthorized`]).
//! 2. A session (`MODE_FULL_INSTALL`, the app's package name, `INSTALL_REASON_USER`, on Android 12+ no user action
//!    asked where the app is its own installer of record), the APK written into it on a thread of its own, synced,
//!    committed with an explicit broadcast to `KompozUpdater$Receiver`.
//! 3. The receiver's statuses ([`step`]): the system's confirmation to show (`PendingUserAction`, the confirmation
//!    started by the receiver), success (the system replaces the process: [`Installed::BySystem`]), or a failure
//!    (`Aborted`, `ConflictingSignature`, `Incompatible`, `Storage`, `Blocked`, `Invalid`, anything else
//!    `InstallFailed` with the system's message).
//!
//! A copy that a store installed (Play, F-Droid …: [`InstallKind::Store`], told by the installer of record) has no
//! install: its updates are that store's, whose page of the app [`hand_off`] opens in place of the release page.
//!
//! Everything but the calls into Java is plain Rust over [`AndroidSide`], tested on every host with a fake one.

#[cfg(target_os = "android")]
pub(crate) mod java;

use crate::install::{InstallEvents, InstallJob, Installed, Installer};
use crate::kind::{Detected, InstallKind};
use crate::state::{AppUpdateState, UpdateError};
use kompoz_http::LocalBoxFuture;
use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};

// PackageInstaller's statuses (`EXTRA_STATUS`).
pub(crate) const STATUS_PENDING_USER_ACTION: i32 = -1;
pub(crate) const STATUS_SUCCESS: i32 = 0;
pub(crate) const STATUS_FAILURE: i32 = 1;
pub(crate) const STATUS_FAILURE_BLOCKED: i32 = 2;
pub(crate) const STATUS_FAILURE_ABORTED: i32 = 3;
pub(crate) const STATUS_FAILURE_INVALID: i32 = 4;
pub(crate) const STATUS_FAILURE_CONFLICT: i32 = 5;
pub(crate) const STATUS_FAILURE_STORAGE: i32 = 6;
pub(crate) const STATUS_FAILURE_INCOMPATIBLE: i32 = 7;
pub(crate) const STATUS_FAILURE_TIMEOUT: i32 = 8;

// What KompozUpdater's `nativeOnEvent` tells (its `kind`): a status of PackageInstaller's, or the permission's
// answer as the activity resumed (its `status` 1: allowed).
pub(crate) const EVENT_STATUS: i32 = 0;
pub(crate) const EVENT_PERMISSION: i32 = 1;

/// What KompozUpdater does for the install, and what it tells about the app (the calls into Java; a test's fake).
pub(crate) trait AndroidSide {
    /// Whether the app may install packages ("install unknown apps": `canRequestPackageInstalls()`).
    fn can_request_installs(&self) -> bool;
    /// The system's "install unknown apps" page for the app opened; the answer told for `id` as the app's activity
    /// resumes ([`EVENT_PERMISSION`]). False where the page couldn't be opened.
    fn ask_permission(&self, id: i32) -> bool;
    /// The APK at `apk` given to a PackageInstaller session (written on a thread of KompozUpdater's own); its
    /// statuses told for `id` ([`EVENT_STATUS`]). False where KompozUpdater couldn't start it.
    fn install(&self, id: i32, apk: &Path) -> bool;
    /// The store `installer`'s page of the app opened (`market://details?id=<pkg>` in that store, else the store
    /// itself); false where neither could be.
    fn open_store(&self, installer: &str) -> bool;
}

/// The install of an APK copy (none for another kind).
pub(crate) fn installer_with(side: Rc<dyn AndroidSide>, detected: &Detected) -> Option<Rc<dyn Installer>> {
    matches!(detected.kind, InstallKind::Android).then(|| Rc::new(ApkInstaller { side }) as Rc<dyn Installer>)
}

/// The install of an APK copy, through KompozUpdater: none where the library's Android module isn't in the app (its
/// updates are the release page's then).
#[cfg(target_os = "android")]
pub(crate) fn installer_for(detected: &Detected) -> Option<Rc<dyn Installer>> {
    installer_with(java::side()?, detected)
}

/// A store's copy (`detected`'s kind [`InstallKind::Store`]): that store's page of the app opened. False for another
/// kind, or where the store couldn't be opened (the release page then).
pub(crate) fn hand_off(side: &dyn AndroidSide, detected: &Detected) -> bool {
    match &detected.kind {
        InstallKind::Store(installer) if !installer.is_empty() => side.open_store(installer),
        _ => false,
    }
}

/// What a status of PackageInstaller's means for the install.
#[derive(Debug, PartialEq)]
pub(crate) enum Step {
    /// The system's confirmation is showing: the install goes on once the user answers.
    UserAction,
    /// Installed: the system replaces the process.
    Done,
    Failed(UpdateError),
}

/// PackageInstaller's `status` (with its `EXTRA_STATUS_MESSAGE`) as the install's step.
pub(crate) fn step(status: i32, message: &str) -> Step {
    match status {
        STATUS_PENDING_USER_ACTION => Step::UserAction,
        STATUS_SUCCESS => Step::Done,
        STATUS_FAILURE_ABORTED => Step::Failed(UpdateError::Aborted),
        STATUS_FAILURE_CONFLICT => Step::Failed(UpdateError::ConflictingSignature),
        // (a lower versionCode too)
        STATUS_FAILURE_INCOMPATIBLE => Step::Failed(UpdateError::Incompatible),
        STATUS_FAILURE_STORAGE => Step::Failed(UpdateError::Storage),
        STATUS_FAILURE_BLOCKED => Step::Failed(UpdateError::Blocked),
        STATUS_FAILURE_INVALID => Step::Failed(UpdateError::Invalid),
        // (STATUS_FAILURE, STATUS_FAILURE_TIMEOUT, a status of a later Android's)
        code => Step::Failed(UpdateError::InstallFailed { code: Some(code), message: message.to_string() }),
    }
}

/// What KompozUpdater tells about one install.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    /// "Install unknown apps" as the activity resumed: allowed or not.
    Permission(bool),
    /// A status of PackageInstaller's, and its message.
    Status(i32, String),
}

impl Event {
    /// The event of KompozUpdater's `nativeOnEvent(id, kind, status, message)`; none for a kind it doesn't have.
    pub(crate) fn of(kind: i32, status: i32, message: String) -> Option<Event> {
        match kind {
            EVENT_STATUS => Some(Event::Status(status, message)),
            EVENT_PERMISSION => Some(Event::Permission(status == 1)),
            _ => None,
        }
    }
}

/// One install's events as they come, from whichever thread Java tells them on, and the waker of the install
/// waiting for them (on the UI thread).
#[derive(Default)]
struct Mailbox {
    inner: Mutex<(VecDeque<Event>, Option<Waker>)>,
}

impl Mailbox {
    fn lock(&self) -> MutexGuard<'_, (VecDeque<Event>, Option<Waker>)> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The installs under way (their ids KompozUpdater tells events for).
static OPEN: Mutex<BTreeMap<i32, Arc<Mailbox>>> = Mutex::new(BTreeMap::new());
static NEXT_ID: AtomicI32 = AtomicI32::new(1);

fn open_sessions() -> MutexGuard<'static, BTreeMap<i32, Arc<Mailbox>>> {
    OPEN.lock().unwrap_or_else(|e| e.into_inner())
}

/// An event told for the install `id` (KompozUpdater's native, any thread): to its mailbox, its install woken; one
/// for an install no longer waiting (cancelled, or an earlier process's session) is dropped.
pub(crate) fn deliver(id: i32, event: Event) {
    let Some(mailbox) = open_sessions().get(&id).cloned() else {
        kompoz_platform_sys::system::log(&format!("kompoz-updater: {event:?} for no install under way ({id})"));
        return;
    };
    let waker = {
        let mut inner = mailbox.lock();
        inner.0.push_back(event);
        inner.1.take()
    };
    if let Some(waker) = waker {
        waker.wake();
    }
}

/// One install's id and its mailbox, open until dropped (the install's end, or its job cancelled).
struct Session {
    id: i32,
    mailbox: Arc<Mailbox>,
}

impl Session {
    fn open() -> Session {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let mailbox = Arc::new(Mailbox::default());
        open_sessions().insert(id, mailbox.clone());
        Session { id, mailbox }
    }

    /// The next event told.
    fn next(&self) -> NextEvent<'_> {
        NextEvent(&self.mailbox)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        open_sessions().remove(&self.id);
    }
}

struct NextEvent<'a>(&'a Mailbox);

impl Future for NextEvent<'_> {
    type Output = Event;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Event> {
        let mut inner = self.0.lock();
        match inner.0.pop_front() {
            Some(event) => Poll::Ready(event),
            None => {
                inner.1 = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

/// An APK copy's install: through PackageInstaller, the permission asked for first where the app hasn't it.
pub(crate) struct ApkInstaller {
    side: Rc<dyn AndroidSide>,
}

impl Installer for ApkInstaller {
    fn install(
        &self,
        job: InstallJob,
        events: InstallEvents,
    ) -> LocalBoxFuture<'static, Result<Installed, UpdateError>> {
        let side = self.side.clone();
        Box::pin(async move {
            let apk = job.file.clone().ok_or(UpdateError::NoAsset)?;
            let info = job.info;
            if !side.can_request_installs() {
                events.set(AppUpdateState::RequiresPermission(info.clone()));
                let session = Session::open();
                if !side.ask_permission(session.id) {
                    return Err(UpdateError::NotAuthorized);
                }
                loop {
                    match session.next().await {
                        Event::Permission(true) => break,
                        Event::Permission(false) => return Err(UpdateError::NotAuthorized),
                        Event::Status(..) => {}
                    }
                }
                events.set(AppUpdateState::Installing(info.clone()));
            }
            let session = Session::open();
            if !side.install(session.id, &apk) {
                return Err(UpdateError::InstallFailed {
                    code: None,
                    message: "KompozUpdater couldn't start PackageInstaller's session".into(),
                });
            }
            loop {
                let Event::Status(status, message) = session.next().await else { continue };
                match step(status, &message) {
                    Step::UserAction => events.set(AppUpdateState::PendingUserAction(info.clone())),
                    Step::Done => return Ok(Installed::BySystem),
                    Step::Failed(error) => return Err(error),
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::tests::{block_on, events, job};
    use std::cell::RefCell;
    use std::path::PathBuf;

    /// KompozUpdater as a test has it: whether the app may install, what each call answers and which events it
    /// tells (on another thread, as the system's broadcasts come on the main thread and the session's writer on
    /// its own), the calls made.
    #[derive(Default)]
    struct FakeSide {
        allowed: bool,
        /// The permission's answer as the activity resumes (none: the page couldn't be opened).
        answer: Option<bool>,
        /// The statuses the session tells (none: KompozUpdater couldn't start it).
        statuses: Option<Vec<(i32, &'static str)>>,
        store_opens: bool,
        calls: RefCell<Vec<String>>,
    }

    fn tell_later(id: i32, events: Vec<Event>) {
        std::thread::spawn(move || {
            for event in events {
                std::thread::sleep(std::time::Duration::from_millis(5));
                deliver(id, event);
            }
        });
    }

    impl AndroidSide for FakeSide {
        fn can_request_installs(&self) -> bool {
            self.calls.borrow_mut().push("can_request_installs".into());
            self.allowed
        }

        fn ask_permission(&self, id: i32) -> bool {
            self.calls.borrow_mut().push("ask_permission".into());
            let Some(answer) = self.answer else { return false };
            // (a status of no meaning here first: only the permission's answer counts)
            tell_later(id, vec![Event::Status(STATUS_SUCCESS, String::new()), Event::Permission(answer)]);
            true
        }

        fn install(&self, id: i32, apk: &Path) -> bool {
            self.calls.borrow_mut().push(format!("install {}", apk.display()));
            let Some(statuses) = &self.statuses else { return false };
            let told = statuses.iter().map(|(s, m)| Event::Status(*s, m.to_string()));
            tell_later(id, std::iter::once(Event::Permission(true)).chain(told).collect());
            true
        }

        fn open_store(&self, installer: &str) -> bool {
            self.calls.borrow_mut().push(format!("open_store {installer}"));
            self.store_opens
        }
    }

    fn apk_job() -> InstallJob {
        let detected = Detected { abis: vec!["arm64-v8a".into()], ..Detected::of(InstallKind::Android) };
        job(
            detected,
            Some(PathBuf::from("/data/user/0/com.plyg.raf/cache/updates/raf-0.2.0-android-arm64.apk")),
            "".into(),
        )
    }

    fn run(side: FakeSide) -> (Result<Installed, UpdateError>, Vec<AppUpdateState>, Vec<String>) {
        let side = Rc::new(side);
        let installer = installer_with(side.clone(), &Detected::of(InstallKind::Android)).unwrap();
        let (events, told) = events();
        let result = block_on(installer.install(apk_job(), events));
        let told = told.borrow().clone();
        let calls = side.calls.borrow().clone();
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

    const APK: &str = "install /data/user/0/com.plyg.raf/cache/updates/raf-0.2.0-android-arm64.apk";

    #[test]
    fn the_receivers_statuses() {
        assert_eq!(step(STATUS_PENDING_USER_ACTION, ""), Step::UserAction);
        assert_eq!(step(STATUS_SUCCESS, ""), Step::Done);
        for (status, error) in [
            (STATUS_FAILURE_ABORTED, UpdateError::Aborted),
            (STATUS_FAILURE_CONFLICT, UpdateError::ConflictingSignature),
            (STATUS_FAILURE_INCOMPATIBLE, UpdateError::Incompatible),
            (STATUS_FAILURE_STORAGE, UpdateError::Storage),
            (STATUS_FAILURE_BLOCKED, UpdateError::Blocked),
            (STATUS_FAILURE_INVALID, UpdateError::Invalid),
        ] {
            assert_eq!(step(status, "ignored"), Step::Failed(error), "{status}");
        }
        for status in [STATUS_FAILURE, STATUS_FAILURE_TIMEOUT, 99] {
            assert_eq!(
                step(status, "INSTALL_FAILED_X: y"),
                Step::Failed(UpdateError::InstallFailed { code: Some(status), message: "INSTALL_FAILED_X: y".into() })
            );
        }
        assert_eq!(Event::of(EVENT_STATUS, 3, "m".into()), Some(Event::Status(3, "m".into())));
        assert_eq!(Event::of(EVENT_PERMISSION, 1, String::new()), Some(Event::Permission(true)));
        assert_eq!(Event::of(EVENT_PERMISSION, 0, String::new()), Some(Event::Permission(false)));
        assert_eq!(Event::of(7, 0, String::new()), None);
    }

    #[test]
    fn allowed_the_install_confirmed_by_the_user() {
        let statuses = vec![(STATUS_PENDING_USER_ACTION, ""), (STATUS_SUCCESS, "")];
        let (result, told, calls) = run(FakeSide { allowed: true, statuses: Some(statuses), ..FakeSide::default() });
        assert!(matches!(result, Ok(Installed::BySystem)));
        assert_eq!(names(&told), ["PendingUserAction"]);
        assert_eq!(calls, ["can_request_installs", APK]);
    }

    #[test]
    fn the_permission_asked_for_then_given() {
        let side = FakeSide { answer: Some(true), statuses: Some(vec![(STATUS_SUCCESS, "")]), ..FakeSide::default() };
        let (result, told, calls) = run(side);
        assert!(matches!(result, Ok(Installed::BySystem)));
        assert_eq!(names(&told), ["RequiresPermission", "Installing"]);
        assert_eq!(calls, ["can_request_installs", "ask_permission", APK]);
    }

    #[test]
    fn the_permission_refused_or_its_page_missing() {
        for answer in [Some(false), None] {
            let side = FakeSide { answer, statuses: Some(vec![(STATUS_SUCCESS, "")]), ..FakeSide::default() };
            let (result, told, calls) = run(side);
            assert_eq!(result.err(), Some(UpdateError::NotAuthorized), "{answer:?}");
            assert_eq!(names(&told), ["RequiresPermission"]);
            assert_eq!(calls, ["can_request_installs", "ask_permission"], "no install");
        }
    }

    #[test]
    fn the_systems_failures() {
        let statuses = vec![(STATUS_PENDING_USER_ACTION, ""), (STATUS_FAILURE_ABORTED, "")];
        let (result, told, _) = run(FakeSide { allowed: true, statuses: Some(statuses), ..FakeSide::default() });
        assert_eq!(result.err(), Some(UpdateError::Aborted), "the confirmation dismissed");
        assert_eq!(names(&told), ["PendingUserAction"]);
        let statuses = vec![(STATUS_FAILURE_CONFLICT, "INSTALL_FAILED_UPDATE_INCOMPATIBLE")];
        let (result, _, _) = run(FakeSide { allowed: true, statuses: Some(statuses), ..FakeSide::default() });
        assert_eq!(result.err(), Some(UpdateError::ConflictingSignature));
        let statuses = vec![(STATUS_FAILURE, "java.io.IOException: no space")];
        let (result, _, _) = run(FakeSide { allowed: true, statuses: Some(statuses), ..FakeSide::default() });
        assert_eq!(
            result.err(),
            Some(UpdateError::InstallFailed { code: Some(1), message: "java.io.IOException: no space".into() })
        );
        let (result, _, _) = run(FakeSide { allowed: true, statuses: None, ..FakeSide::default() });
        assert!(matches!(result, Err(UpdateError::InstallFailed { code: None, .. })), "not started");
    }

    #[test]
    fn no_file_no_install() {
        let side = Rc::new(FakeSide { allowed: true, ..FakeSide::default() });
        let installer = installer_with(side.clone(), &Detected::of(InstallKind::Android)).unwrap();
        let mut job = apk_job();
        job.file = None;
        assert_eq!(block_on(installer.install(job, events().0)).err(), Some(UpdateError::NoAsset));
        assert!(side.calls.borrow().is_empty());
    }

    #[test]
    fn only_an_apk_copy_has_the_install() {
        let side: Rc<dyn AndroidSide> = Rc::new(FakeSide::default());
        assert!(installer_with(side.clone(), &Detected::of(InstallKind::Android)).is_some());
        for kind in [InstallKind::Store("com.android.vending".into()), InstallKind::None, InstallKind::AppImage] {
            assert!(installer_with(side.clone(), &Detected::of(kind)).is_none());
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

    #[test]
    fn an_event_for_no_install_is_dropped() {
        // (an earlier process's session, or a cancelled install's)
        deliver(-5, Event::Status(STATUS_SUCCESS, String::new()));
        let session = Session::open();
        let id = session.id;
        deliver(id, Event::Permission(true));
        assert_eq!(block_on(session.next()), Event::Permission(true));
        drop(session);
        assert!(!open_sessions().contains_key(&id));
        deliver(id, Event::Permission(true));
    }
}
