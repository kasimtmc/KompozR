//! The install's flow over a backend of the test's own, on every host: the permission asked for and given or
//! refused, the system's confirmation, its failures, the events of no install dropped, PackageInstaller's statuses
//! as the install's errors.

use kompoz_package_installer::session::*;
use kompoz_package_installer::{
    InstallError, InstallOptions, InstallState, PackageInstallerBackend, install_package, install_package_with,
};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake, Waker};
use std::time::Duration;

struct Unpark(std::thread::Thread);
impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

fn block_on<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    loop {
        if let Poll::Ready(v) = future.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::park_timeout(Duration::from_millis(50));
    }
}

/// The system's installer as a test has it: whether the app may install, what each call answers and which events
/// it tells (on another thread, as the system's broadcasts come), the calls made.
#[derive(Default)]
struct Fake {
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
            std::thread::sleep(Duration::from_millis(5));
            deliver(id, event);
        }
    });
}

impl PackageInstallerBackend for Fake {
    fn can_request_installs(&self) -> bool {
        self.calls.lock().unwrap().push("can_request_installs".into());
        self.allowed
    }

    fn ask_permission(&self, id: i32) -> bool {
        self.calls.lock().unwrap().push("ask_permission".into());
        let Some(answer) = self.answer else { return false };
        // (a status of no meaning here first: only the permission's answer counts)
        tell_later(id, vec![Event::Status(STATUS_SUCCESS, String::new()), Event::Permission(answer)]);
        true
    }

    fn install(&self, id: i32, apk: &Path, options: &InstallOptions) -> bool {
        let name = options.package_name.as_deref().unwrap_or("-");
        let confirm = options.require_user_action;
        self.calls.lock().unwrap().push(format!("install {} {name} {confirm}", apk.file_name().unwrap().display()));
        let Some(statuses) = &self.statuses else { return false };
        let told = statuses.iter().map(|(s, m)| Event::Status(*s, m.to_string()));
        tell_later(id, std::iter::once(Event::Permission(true)).chain(told).collect());
        true
    }
}

fn apk() -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kompoz-package-installer");
    std::fs::create_dir_all(&dir).unwrap();
    let apk = dir.join("raf-0.2.0.apk");
    std::fs::write(&apk, b"PK").unwrap();
    apk
}

fn run(fake: Fake, options: InstallOptions) -> (Result<(), InstallError>, Vec<InstallState>, Vec<String>) {
    let fake = Arc::new(fake);
    let mut states = Vec::new();
    let result = block_on(install_package_with(fake.clone(), apk(), options, |s| states.push(s)));
    let calls = fake.calls.lock().unwrap().clone();
    (result, states, calls)
}

const INSTALL: &str = "install raf-0.2.0.apk - true";

#[test]
fn the_receivers_statuses() {
    assert_eq!(step(STATUS_PENDING_USER_ACTION, ""), Step::UserAction);
    assert_eq!(step(STATUS_SUCCESS, ""), Step::Done);
    for (status, error) in [
        (STATUS_FAILURE_ABORTED, InstallError::Aborted),
        (STATUS_FAILURE_CONFLICT, InstallError::ConflictingSignature),
        (STATUS_FAILURE_INCOMPATIBLE, InstallError::Incompatible),
        (STATUS_FAILURE_STORAGE, InstallError::Storage),
        (STATUS_FAILURE_BLOCKED, InstallError::Blocked),
        (STATUS_FAILURE_INVALID, InstallError::Invalid),
    ] {
        assert_eq!(step(status, "ignored"), Step::Failed(error), "{status}");
    }
    for status in [STATUS_FAILURE, STATUS_FAILURE_TIMEOUT, 99] {
        assert_eq!(
            step(status, "INSTALL_FAILED_X: y"),
            Step::Failed(InstallError::Failed { code: Some(status), message: "INSTALL_FAILED_X: y".into() })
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
    let (result, states, calls) =
        run(Fake { allowed: true, statuses: Some(statuses), ..Fake::default() }, InstallOptions::default());
    assert_eq!(result, Ok(()));
    assert_eq!(states, [InstallState::PendingUserAction]);
    assert_eq!(calls, ["can_request_installs", INSTALL]);
}

#[test]
fn the_options_reach_the_session() {
    let options = InstallOptions { package_name: Some("com.plyg.raf".into()), require_user_action: false };
    let (result, _, calls) =
        run(Fake { allowed: true, statuses: Some(vec![(STATUS_SUCCESS, "")]), ..Fake::default() }, options);
    assert_eq!(result, Ok(()));
    assert_eq!(calls[1], "install raf-0.2.0.apk com.plyg.raf false");
}

#[test]
fn the_permission_asked_for_then_given() {
    let fake = Fake { answer: Some(true), statuses: Some(vec![(STATUS_SUCCESS, "")]), ..Fake::default() };
    let (result, states, calls) = run(fake, InstallOptions::default());
    assert_eq!(result, Ok(()));
    assert_eq!(states, [InstallState::RequiresPermission, InstallState::Installing]);
    assert_eq!(calls, ["can_request_installs", "ask_permission", INSTALL]);
}

#[test]
fn the_permission_refused_or_its_page_missing() {
    for answer in [Some(false), None] {
        let fake = Fake { answer, statuses: Some(vec![(STATUS_SUCCESS, "")]), ..Fake::default() };
        let (result, states, calls) = run(fake, InstallOptions::default());
        assert_eq!(result, Err(InstallError::NotAuthorized), "{answer:?}");
        assert_eq!(states, [InstallState::RequiresPermission]);
        assert_eq!(calls, ["can_request_installs", "ask_permission"], "no install");
    }
}

#[test]
fn the_systems_failures() {
    let statuses = vec![(STATUS_PENDING_USER_ACTION, ""), (STATUS_FAILURE_ABORTED, "")];
    let (result, states, _) =
        run(Fake { allowed: true, statuses: Some(statuses), ..Fake::default() }, InstallOptions::default());
    assert_eq!(result, Err(InstallError::Aborted), "the confirmation dismissed");
    assert_eq!(states, [InstallState::PendingUserAction]);
    let statuses = vec![(STATUS_FAILURE, "java.io.IOException: no space")];
    let (result, _, _) =
        run(Fake { allowed: true, statuses: Some(statuses), ..Fake::default() }, InstallOptions::default());
    assert_eq!(result, Err(InstallError::Failed { code: Some(1), message: "java.io.IOException: no space".into() }));
    let (result, _, _) = run(Fake { allowed: true, statuses: None, ..Fake::default() }, InstallOptions::default());
    assert!(matches!(result, Err(InstallError::Failed { code: None, .. })), "not started");
}

#[test]
fn no_file_no_install_and_no_backend_none() {
    let fake = Arc::new(Fake { allowed: true, ..Fake::default() });
    let missing = PathBuf::from("/nonexistent/x.apk");
    let result = block_on(install_package_with(fake.clone(), missing.clone(), InstallOptions::default(), |_| {}));
    assert_eq!(result, Err(InstallError::NotFound(missing)));
    assert!(fake.calls.lock().unwrap().is_empty());
    // (no test sets the process's backend: none here, as on a desktop)
    assert!(!kompoz_package_installer::is_package_installer_available());
    assert_eq!(block_on(install_package(apk(), InstallOptions::default(), |_| {})), Err(InstallError::Unsupported));
}

#[test]
fn an_event_for_no_install_is_dropped() {
    // (an earlier process's session, or a cancelled install's)
    deliver(-5, Event::Status(STATUS_SUCCESS, String::new()));
    let session = Session::open();
    let id = session.id();
    deliver(id, Event::Permission(true));
    assert_eq!(block_on(session.next()), Event::Permission(true));
    drop(session);
    assert!(!Session::is_open(id));
    deliver(id, Event::Permission(true));
}
