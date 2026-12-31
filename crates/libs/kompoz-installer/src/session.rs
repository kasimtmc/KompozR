//! An install's events, from whichever thread the system tells them on, to the install waiting for them: each install
//! a [`Session`] of its own (its id what the backend tells events for), [`deliver`] the way in (KompozPackageInstaller's
//! native, a test's backend), and PackageInstaller's statuses as the install's steps ([`step`]).

use crate::InstallError;
use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};

// PackageInstaller's statuses (`EXTRA_STATUS`).
pub const STATUS_PENDING_USER_ACTION: i32 = -1;
pub const STATUS_SUCCESS: i32 = 0;
pub const STATUS_FAILURE: i32 = 1;
pub const STATUS_FAILURE_BLOCKED: i32 = 2;
pub const STATUS_FAILURE_ABORTED: i32 = 3;
pub const STATUS_FAILURE_INVALID: i32 = 4;
pub const STATUS_FAILURE_CONFLICT: i32 = 5;
pub const STATUS_FAILURE_STORAGE: i32 = 6;
pub const STATUS_FAILURE_INCOMPATIBLE: i32 = 7;
pub const STATUS_FAILURE_TIMEOUT: i32 = 8;

// What KompozPackageInstaller's `nativeOnEvent` tells (its `kind`): a status of PackageInstaller's, or the
// permission's answer as the activity resumed (its `status` 1: allowed).
pub const EVENT_STATUS: i32 = 0;
pub const EVENT_PERMISSION: i32 = 1;

/// What a status of PackageInstaller's means for the install.
#[derive(Debug, PartialEq)]
pub enum InstallStep {
    /// The system's confirmation is showing: the install goes on once the user answers.
    UserAction,
    /// Installed.
    Done,
    Failed(InstallError),
}

/// PackageInstaller's `status` (with its `EXTRA_STATUS_MESSAGE`) as the install's step.
pub fn step(status: i32, message: &str) -> InstallStep {
    match status {
        STATUS_PENDING_USER_ACTION => InstallStep::UserAction,
        STATUS_SUCCESS => InstallStep::Done,
        STATUS_FAILURE_ABORTED => InstallStep::Failed(InstallError::Aborted),
        STATUS_FAILURE_CONFLICT => InstallStep::Failed(InstallError::ConflictingSignature),
        // (a lower versionCode too)
        STATUS_FAILURE_INCOMPATIBLE => InstallStep::Failed(InstallError::Incompatible),
        STATUS_FAILURE_STORAGE => InstallStep::Failed(InstallError::Storage),
        STATUS_FAILURE_BLOCKED => InstallStep::Failed(InstallError::Blocked),
        STATUS_FAILURE_INVALID => InstallStep::Failed(InstallError::Invalid),
        // (STATUS_FAILURE, STATUS_FAILURE_TIMEOUT, a status of a later Android's)
        code => InstallStep::Failed(InstallError::Failed { code: Some(code), message: message.to_string() }),
    }
}

/// What the backend tells about one install.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// "Install unknown apps" as the activity resumed: allowed or not.
    Permission(bool),
    /// A status of PackageInstaller's, and its message.
    Status(i32, String),
}

impl Event {
    /// The event of `nativeOnEvent(id, kind, status, message)`; none for a kind it doesn't have.
    pub fn of(kind: i32, status: i32, message: String) -> Option<Event> {
        match kind {
            EVENT_STATUS => Some(Event::Status(status, message)),
            EVENT_PERMISSION => Some(Event::Permission(status == 1)),
            _ => None,
        }
    }
}

/// One install's events as they come, and the waker of the install waiting for them.
#[derive(Default)]
struct Mailbox {
    inner: Mutex<(VecDeque<Event>, Option<Waker>)>,
}

impl Mailbox {
    fn lock(&self) -> MutexGuard<'_, (VecDeque<Event>, Option<Waker>)> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The installs under way.
static OPEN: Mutex<BTreeMap<i32, Arc<Mailbox>>> = Mutex::new(BTreeMap::new());
static NEXT_ID: AtomicI32 = AtomicI32::new(1);

fn open_sessions() -> MutexGuard<'static, BTreeMap<i32, Arc<Mailbox>>> {
    OPEN.lock().unwrap_or_else(|e| e.into_inner())
}

/// An event told for the install `id` (any thread): to its mailbox, its install woken; one for an install no longer
/// waiting (cancelled, or an earlier process's session) is dropped.
pub fn deliver(id: i32, event: Event) {
    let Some(mailbox) = open_sessions().get(&id).cloned() else {
        kompoz_platform_sys::system::log(&format!("kompoz-installer: {event:?} for no install under way ({id})"));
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

/// One install's id and its mailbox, open until dropped (the install's end, or its future dropped).
pub struct Session {
    id: i32,
    mailbox: Arc<Mailbox>,
}

impl Session {
    /// A new install's.
    pub fn open() -> Session {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let mailbox = Arc::new(Mailbox::default());
        open_sessions().insert(id, mailbox.clone());
        Session { id, mailbox }
    }

    /// The id the backend tells its events for.
    pub fn id(&self) -> i32 {
        self.id
    }

    /// The next event told.
    pub fn next(&self) -> impl Future<Output = Event> + '_ {
        NextEvent(&self.mailbox)
    }

    /// Whether it is still open (a test's).
    pub fn is_open(id: i32) -> bool {
        open_sessions().contains_key(&id)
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
