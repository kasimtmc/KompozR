//! KompozR's secret store, a KompozR library: small secrets (a token, a key) kept by the system for the app, read
//! back, deleted. [`SecretStore`] is one app's namespace in it (its *service*: the app's id unless one is given); its
//! functions suspend while the system works (a worker thread does it), and may show the system's own prompt (Linux's
//! keyring unlocked, macOS's keychain access allowed).
//!
//! ```text
//! val store = SecretStore()
//! scope.launch {
//!     store.setString("token", token).getOrThrow()
//!     val back: String? = store.getString("token").getOrThrow()   // null: none was kept
//!     store.delete("token")
//! }
//! ```
//!
//! What keeps them is the platform's ([`SecretBackend`]), this library's own backends, set by its installer as the
//! platform starts ([`set_secret_backend`]): the Secret Service (GNOME Keyring, KWallet, KeePassXC) on Linux
//! (`linux`), the login keychain on macOS (`macos`), the Credential Manager on Windows (`windows`; at most 2560 bytes
//! a secret), on Android files of the app's encrypted with a key the Android Keystore holds (`android`, with the
//! Kotlin half in this crate's `android/` Gradle module: the key never leaves the Keystore). The web and the headless
//! platform have none ([`SecretStoreError::Unavailable`]): see docs/limits.md.
//!
//! The values are bytes as they were given: what encrypts them on the disk is the system's. An app that wants its own
//! encryption on top does it before [`set`](SecretStore::set).
//!
//! Tests set a [`MemorySecretBackend`] (or give a store one: [`SecretStore::with_backend`]).
//!
//! (stage 20 U2) A KompozR library: the umbrella `kompoz` links it (`kompoz::secrets`, its names in the prelude); an
//! app on the crates directly names it once: `kompoz_platform::link_libraries!(kompoz_secrets);`.

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

// The platforms' backends (stage 20 WP4: kompoz-platform's until then); Android's answers are read on every host.
#[cfg(any(target_os = "android", test))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod android;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

// (stage 20) The library's installer: the platform's secret store set as a platform starts (Android's as its natives
// load, where the app's classes are found), the last set kept; none on the web and the headless platform.
fn start(start: &kompoz_platform_sys::library::Start) {
    #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
    use kompoz_platform_sys::library::PlatformKind;
    match start.platform {
        #[cfg(target_os = "linux")]
        PlatformKind::Wayland | PlatformKind::X11 => linux::install(),
        #[cfg(windows)]
        PlatformKind::Windows => windows::install(),
        #[cfg(target_os = "macos")]
        PlatformKind::MacOs => macos::install(),
        _ => {}
    }
}

#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-secrets").on_jni_load(jni_load).on_start(start)
);
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-secrets").on_start(start));

use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, RwLock};
use std::task::{Context, Poll, Waker};

/// Why a secret couldn't be kept, read or deleted. A secret that isn't there is no error: [`SecretStore::get`]
/// gives `None`, [`SecretStore::delete`] `false`.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum SecretStoreError {
    /// The store is locked and wasn't unlocked (the system asked for no unlocking, or couldn't).
    Locked,
    /// The user closed the system's prompt (to unlock the keyring, to let the app at its keychain item).
    UserCanceled,
    /// There is no secret store here: the platform has none (the web), or its service isn't running (no Secret
    /// Service on the session bus), or the app isn't let at it (a Flatpak without the permission). Why, in words.
    Unavailable(String),
    /// The secret is larger than the platform keeps (Windows' Credential Manager: 2560 bytes).
    ///
    /// Kotlin: `SecretStoreError.TooLarge(size: Int, max: Int)`
    TooLarge { size: usize, max: usize },
    /// A key or a service the store can't take: empty, or with a NUL in it (a service with a `/`).
    InvalidKey(String),
    /// What the system said went wrong otherwise, in its words.
    Platform(String),
}

impl SecretStoreError {
    /// Whether the user said no ([`UserCanceled`](SecretStoreError::UserCanceled)).
    pub fn is_user_canceled(&self) -> bool {
        *self == SecretStoreError::UserCanceled
    }

    /// Whether there is no secret store to ask ([`Unavailable`](SecretStoreError::Unavailable)).
    pub fn is_unavailable(&self) -> bool {
        matches!(self, SecretStoreError::Unavailable(_))
    }
}

impl fmt::Display for SecretStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SecretStoreError::Locked => f.write_str("the secret store is locked"),
            SecretStoreError::UserCanceled => f.write_str("the user canceled the secret store's prompt"),
            SecretStoreError::Unavailable(why) => write!(f, "no secret store: {why}"),
            SecretStoreError::TooLarge { size, max } => {
                write!(f, "the secret is {size} bytes, the secret store keeps at most {max}")
            }
            SecretStoreError::InvalidKey(why) => write!(f, "not a secret's key: {why}"),
            SecretStoreError::Platform(why) => write!(f, "the secret store: {why}"),
        }
    }
}

impl std::error::Error for SecretStoreError {}

// ---- The platform's contract ----------------------------------------------------------------------------------------

struct CancelState {
    cancelled: bool,
    on_cancel: Vec<Box<dyn FnOnce() + Send>>,
}

/// Whether the coroutine waiting for an operation was cancelled (its future dropped before the answer came): what a
/// backend that waits for the user (an unlock prompt) takes its prompt away on. Clones are the same token.
#[derive(Clone)]
pub struct SecretCancel(Arc<Mutex<CancelState>>);

impl SecretCancel {
    /// A token not cancelled.
    pub fn new() -> SecretCancel {
        SecretCancel(Arc::new(Mutex::new(CancelState { cancelled: false, on_cancel: Vec::new() })))
    }

    /// Whether it was cancelled.
    pub fn is_cancelled(&self) -> bool {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).cancelled
    }

    /// `f` run once it is cancelled (now, if it was), on the thread cancelling it.
    pub fn on_cancel(&self, f: impl FnOnce() + Send + 'static) {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if s.cancelled {
            drop(s);
            f();
        } else {
            s.on_cancel.push(Box::new(f));
        }
    }

    /// Cancels it: what [`on_cancel`](SecretCancel::on_cancel) was given runs (once).
    pub fn cancel(&self) {
        let todo = {
            let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
            s.cancelled = true;
            std::mem::take(&mut s.on_cancel)
        };
        for f in todo {
            f();
        }
    }
}

impl Default for SecretCancel {
    fn default() -> SecretCancel {
        SecretCancel::new()
    }
}

impl fmt::Debug for SecretCancel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SecretCancel({})", self.is_cancelled())
    }
}

/// A platform's secret store: blocking calls, made on [`SecretStore`]'s worker thread (never the UI thread), one at a
/// time. `service` and `key` are checked before (not empty, no NUL); a value is no larger than
/// [`max_size`](SecretBackend::max_size).
pub trait SecretBackend: Send + Sync {
    /// The service of a store not given one ([`SecretStore::new`]): the app's id.
    fn default_service(&self) -> String;

    /// The largest secret it keeps, if it has a limit.
    fn max_size(&self) -> Option<usize> {
        None
    }

    /// `value` kept as `key`'s of `service` (what was kept before replaced).
    fn set(&self, service: &str, key: &str, value: &[u8], cancel: &SecretCancel) -> Result<(), SecretStoreError>;

    /// What is kept as `key`'s of `service`; none: nothing is.
    fn get(&self, service: &str, key: &str, cancel: &SecretCancel) -> Result<Option<Vec<u8>>, SecretStoreError>;

    /// What is kept as `key`'s of `service` deleted; whether there was something.
    fn delete(&self, service: &str, key: &str, cancel: &SecretCancel) -> Result<bool, SecretStoreError>;
}

static BACKEND: RwLock<Option<Arc<dyn SecretBackend>>> = RwLock::new(None);

/// The platform's secret store from now on (none: there is none); this library's installer sets it as the platform
/// starts, a test may set its own ([`MemorySecretBackend`]).
pub fn set_secret_backend(backend: Option<Arc<dyn SecretBackend>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The platform's secret store, if it set one.
pub fn secret_backend() -> Option<Arc<dyn SecretBackend>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Secrets kept in the process's memory, lost as it ends: a test's backend (and what an app's tests set in place
/// of the system's: `set_secret_backend(Some(Arc::new(MemorySecretBackend::new())))`).
pub struct MemorySecretBackend {
    secrets: Mutex<HashMap<(String, String), Vec<u8>>>,
    max_size: Option<usize>,
    service: String,
}

impl MemorySecretBackend {
    /// An empty one, without a size limit, its default service `"test"`.
    pub fn new() -> MemorySecretBackend {
        MemorySecretBackend { secrets: Mutex::default(), max_size: None, service: "test".into() }
    }

    /// Its largest secret (as Windows' 2560 bytes).
    pub fn with_max_size(mut self, max_size: usize) -> MemorySecretBackend {
        self.max_size = Some(max_size);
        self
    }

    /// Its default service (the app's id it stands for).
    pub fn with_default_service(mut self, service: impl Into<String>) -> MemorySecretBackend {
        self.service = service.into();
        self
    }

    /// How many secrets it keeps, of every service.
    pub fn len(&self) -> usize {
        self.secrets.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    /// Whether it keeps none.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Default for MemorySecretBackend {
    fn default() -> MemorySecretBackend {
        MemorySecretBackend::new()
    }
}

impl SecretBackend for MemorySecretBackend {
    fn default_service(&self) -> String {
        self.service.clone()
    }

    fn max_size(&self) -> Option<usize> {
        self.max_size
    }

    fn set(&self, service: &str, key: &str, value: &[u8], _: &SecretCancel) -> Result<(), SecretStoreError> {
        let mut secrets = self.secrets.lock().unwrap_or_else(|e| e.into_inner());
        secrets.insert((service.into(), key.into()), value.to_vec());
        Ok(())
    }

    fn get(&self, service: &str, key: &str, _: &SecretCancel) -> Result<Option<Vec<u8>>, SecretStoreError> {
        let secrets = self.secrets.lock().unwrap_or_else(|e| e.into_inner());
        Ok(secrets.get(&(service.into(), key.into())).cloned())
    }

    fn delete(&self, service: &str, key: &str, _: &SecretCancel) -> Result<bool, SecretStoreError> {
        let mut secrets = self.secrets.lock().unwrap_or_else(|e| e.into_inner());
        Ok(secrets.remove(&(service.into(), key.into())).is_some())
    }
}

// ---- The answer, waited for -----------------------------------------------------------------------------------------

struct Shared<T> {
    answer: Option<T>,
    waker: Option<Waker>,
}

/// An operation's answer waited for; dropped before it came, the operation's token is cancelled.
struct Waiting<T> {
    shared: Arc<Mutex<Shared<T>>>,
    cancel: SecretCancel,
}

impl<T> Future for Waiting<T> {
    type Output = T;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        let mut s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        match s.answer.take() {
            Some(answer) => Poll::Ready(answer),
            None => {
                s.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

impl<T> Drop for Waiting<T> {
    fn drop(&mut self) {
        // (answered or not: a backend still waiting for the user stops)
        self.cancel.cancel();
    }
}

/// Where an operation's answer goes; dropped without one (the backend panicked), a platform error is given.
struct Answer<T> {
    shared: Option<Arc<Mutex<Shared<Result<T, SecretStoreError>>>>>,
}

impl<T> Answer<T> {
    fn give(mut self, answer: Result<T, SecretStoreError>) {
        if let Some(shared) = self.shared.take() {
            let waker = {
                let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
                s.answer = Some(answer);
                s.waker.take()
            };
            if let Some(w) = waker {
                w.wake();
            }
        }
    }
}

impl<T> Drop for Answer<T> {
    fn drop(&mut self) {
        if self.shared.is_some() {
            let failed = Answer { shared: self.shared.take() };
            failed.give(Err(SecretStoreError::Platform("the secret store's call failed".into())));
        }
    }
}

type Job = Box<dyn FnOnce() + Send>;

/// `job` run on the secret store's worker thread (started as it is first needed, one for the process: the
/// operations are done in the order they were asked for); on the web, which has no threads, at once.
fn run(job: Job) {
    #[cfg(target_family = "wasm")]
    job();
    #[cfg(not(target_family = "wasm"))]
    {
        use std::sync::mpsc::{Sender, channel};
        static WORKER: Mutex<Option<Sender<Job>>> = Mutex::new(None);
        let mut worker = WORKER.lock().unwrap_or_else(|e| e.into_inner());
        let job = match worker.as_ref() {
            Some(w) => match w.send(job) {
                Ok(()) => return,
                Err(failed) => failed.0,
            },
            None => job,
        };
        let (send, jobs) = channel::<Job>();
        let started = std::thread::Builder::new().name("kompoz-secrets".into()).spawn(move || {
            for job in jobs {
                // (a backend's panic fails its own operation, not the worker)
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
            }
        });
        match started {
            Ok(_) => {
                let _ = send.send(job);
                *worker = Some(send);
            }
            // (no thread: the job dropped, its answer a platform error)
            Err(_) => drop(job),
        }
    }
}

// ---- The store ------------------------------------------------------------------------------------------------------

/// One app's secrets in the system's secret store: its service (the app's id unless one is given) and the key of
/// each secret. Any number of stores of the same service are the same secrets.
#[derive(Clone, Default)]
pub struct SecretStore {
    service: Option<String>,
    backend: Option<Arc<dyn SecretBackend>>,
}

/// The app's secrets ([`SecretStore::new`]), or another service's (another app of the same author's, a part of the
/// app's kept apart).
///
/// Kotlin: `SecretStore(service: String? = null)`
#[kompoz_runtime::named(type)]
pub fn SecretStore(#[default(None)] service: Option<String>) -> SecretStore {
    SecretStore { service, backend: None }
}

impl SecretStore {
    /// The app's secrets: its service the app's id (`dev.kompozr.showcase`).
    pub fn new() -> SecretStore {
        SecretStore::default()
    }

    /// The secrets of `service` (an id of the app's own: another app's secrets aren't reached by its name on every
    /// platform: Android's are the app's files).
    pub fn with_service(service: impl Into<String>) -> SecretStore {
        SecretStore { service: Some(service.into()), backend: None }
    }

    /// This store on `backend` in place of the platform's (a test's).
    pub fn with_backend(mut self, backend: Arc<dyn SecretBackend>) -> SecretStore {
        self.backend = Some(backend);
        self
    }

    /// Its service: the one it was given, else the platform's for the app (its id); empty where there is no secret
    /// store.
    pub fn service(&self) -> String {
        match (&self.service, self.backend()) {
            (Some(service), _) => service.clone(),
            (None, Some(backend)) => backend.default_service(),
            (None, None) => String::new(),
        }
    }

    /// Whether the platform has a secret store (it may still be unavailable when asked: a Secret Service that
    /// isn't running).
    pub fn is_supported(&self) -> bool {
        self.backend().is_some()
    }

    fn backend(&self) -> Option<Arc<dyn SecretBackend>> {
        self.backend.clone().or_else(secret_backend)
    }

    /// `op` of the backend run on the worker, with the service and key checked.
    fn call<T: Send + 'static>(
        &self,
        key: &str,
        op: impl FnOnce(&dyn SecretBackend, &str, &str, &SecretCancel) -> Result<T, SecretStoreError> + Send + 'static,
    ) -> Waiting<Result<T, SecretStoreError>> {
        let shared = Arc::new(Mutex::new(Shared { answer: None, waker: None }));
        let cancel = SecretCancel::new();
        let answer = Answer { shared: Some(shared.clone()) };
        let checked = match self.backend() {
            None => Err(SecretStoreError::Unavailable("the platform has no secret store".into())),
            Some(backend) => {
                let service = self.service.clone().unwrap_or_else(|| backend.default_service());
                check("service", &service).and(check("key", key)).map(|()| (backend, service))
            }
        };
        match checked {
            Err(e) => answer.give(Err(e)),
            Ok((backend, service)) => {
                let (key, token) = (key.to_string(), cancel.clone());
                run(Box::new(move || {
                    if token.is_cancelled() {
                        return; // (nobody waits: not done)
                    }
                    answer.give(op(&*backend, &service, &key, &token));
                }));
            }
        }
        Waiting { shared, cancel }
    }

    /// `value` kept as `key`'s secret (what was kept before replaced).
    pub async fn set(&self, key: &str, value: &[u8]) -> Result<(), SecretStoreError> {
        let max = self.backend().and_then(|b| b.max_size());
        if let Some(max) = max.filter(|max| value.len() > *max) {
            return Err(SecretStoreError::TooLarge { size: value.len(), max });
        }
        let value = value.to_vec();
        self.call(key, move |b, service, key, cancel| b.set(service, key, &value, cancel)).await
    }

    /// `key`'s secret; none: nothing is kept as it.
    pub async fn get(&self, key: &str) -> Result<Option<Vec<u8>>, SecretStoreError> {
        self.call(key, |b, service, key, cancel| b.get(service, key, cancel)).await
    }

    /// `value` kept as `key`'s secret, in UTF-8.
    pub async fn set_string(&self, key: &str, value: &str) -> Result<(), SecretStoreError> {
        self.set(key, value.as_bytes()).await
    }

    /// `key`'s secret as text; none: nothing is kept as it. One that isn't UTF-8 is a
    /// [`Platform`](SecretStoreError::Platform) error.
    pub async fn get_string(&self, key: &str) -> Result<Option<String>, SecretStoreError> {
        match self.get(key).await? {
            None => Ok(None),
            Some(bytes) => String::from_utf8(bytes)
                .map(Some)
                .map_err(|_| SecretStoreError::Platform(format!("the secret {key:?} isn't UTF-8 text"))),
        }
    }

    /// `key`'s secret deleted; whether there was one.
    pub async fn delete(&self, key: &str) -> Result<bool, SecretStoreError> {
        self.call(key, |b, service, key, cancel| b.delete(service, key, cancel)).await
    }
}

/// A service or a key the stores take: not empty, no NUL (C's strings end there); a service without a `/` (an app's
/// id: Windows' credentials are named `service/key`).
fn check(what: &str, name: &str) -> Result<(), SecretStoreError> {
    if what == "service" && name.contains('/') {
        return Err(SecretStoreError::InvalidKey(format!("the service {name:?} has a '/'")));
    }
    if name.is_empty() {
        return Err(SecretStoreError::InvalidKey(format!("the {what} is empty")));
    }
    if name.contains('\0') {
        return Err(SecretStoreError::InvalidKey(format!("the {what} {name:?} has a NUL")));
    }
    Ok(())
}

impl PartialEq for SecretStore {
    /// The same service on the same backend.
    fn eq(&self, other: &SecretStore) -> bool {
        let same_backend = match (&self.backend, &other.backend) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        same_backend && self.service == other.service
    }
}

impl fmt::Debug for SecretStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SecretStore").field("service", &self.service).finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::task::Wake;
    use std::time::Duration;

    /// A future polled to its end on this thread (the worker wakes it).
    fn block_on<F: Future>(f: F) -> F::Output {
        struct Unpark(std::thread::Thread);
        impl Wake for Unpark {
            fn wake(self: Arc<Self>) {
                self.0.unpark();
            }
        }
        let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
        let mut cx = Context::from_waker(&waker);
        let mut f = std::pin::pin!(f);
        loop {
            if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
                return v;
            }
            std::thread::park_timeout(Duration::from_millis(50));
        }
    }

    fn store() -> (SecretStore, Arc<MemorySecretBackend>) {
        let backend = Arc::new(MemorySecretBackend::new().with_default_service("dev.kompozr.test"));
        (SecretStore::new().with_backend(backend.clone()), backend)
    }

    #[test]
    fn secrets_are_kept_read_and_deleted() {
        let (store, backend) = store();
        assert_eq!(store.service(), "dev.kompozr.test");
        assert_eq!(block_on(store.get("token")), Ok(None));
        block_on(store.set("token", &[1, 2, 3])).unwrap();
        assert_eq!(block_on(store.get("token")), Ok(Some(vec![1, 2, 3])));
        block_on(store.set_string("token", "yeni")).unwrap();
        assert_eq!(block_on(store.get_string("token")), Ok(Some("yeni".into())));
        assert_eq!(backend.len(), 1);
        assert_eq!(block_on(store.delete("token")), Ok(true));
        assert_eq!(block_on(store.delete("token")), Ok(false));
        assert_eq!(block_on(store.get_string("token")), Ok(None));
        assert!(backend.is_empty());
    }

    #[test]
    fn services_are_kept_apart() {
        let (app, backend) = store();
        let other = SecretStore::with_service("dev.kompozr.other").with_backend(backend.clone());
        block_on(app.set_string("k", "app")).unwrap();
        block_on(other.set_string("k", "other")).unwrap();
        assert_eq!(block_on(app.get_string("k")), Ok(Some("app".into())));
        assert_eq!(block_on(other.get_string("k")), Ok(Some("other".into())));
        assert_eq!(backend.len(), 2);
        // (Kotlin's constructor without a service: the app's)
        assert_eq!(SecretStore(), SecretStore::new());
        assert_ne!(SecretStore::new(), SecretStore::with_service("x"));
    }

    #[test]
    fn what_cant_be_kept_is_told() {
        let backend = Arc::new(MemorySecretBackend::new().with_max_size(4));
        let store = SecretStore::new().with_backend(backend);
        assert_eq!(block_on(store.set("k", &[0; 5])), Err(SecretStoreError::TooLarge { size: 5, max: 4 }));
        block_on(store.set("k", &[0; 4])).unwrap();
        assert!(matches!(block_on(store.get("")), Err(SecretStoreError::InvalidKey(_))));
        assert!(matches!(block_on(store.set("a\0b", b"x")), Err(SecretStoreError::InvalidKey(_))));
        let nameless = SecretStore::with_service("").with_backend(Arc::new(MemorySecretBackend::new()));
        assert!(matches!(block_on(nameless.get("k")), Err(SecretStoreError::InvalidKey(_))));
        let slashed = SecretStore::with_service("a/b").with_backend(Arc::new(MemorySecretBackend::new()));
        assert!(matches!(block_on(slashed.get("k")), Err(SecretStoreError::InvalidKey(_))));
        block_on(store.set("a/b", b"x")).unwrap(); // (a key may have one)
        block_on(store.set("bytes", &[0xff, 0xfe])).unwrap();
        assert!(matches!(block_on(store.get_string("bytes")), Err(SecretStoreError::Platform(_))));
    }

    /// A backend that fails as it is told, or waits until its operation is cancelled.
    struct Failing {
        error: Option<SecretStoreError>,
        waiting: Option<mpsc::Sender<SecretCancel>>,
        calls: AtomicUsize,
    }

    impl SecretBackend for Failing {
        fn default_service(&self) -> String {
            "failing".into()
        }
        fn set(&self, _: &str, _: &str, _: &[u8], cancel: &SecretCancel) -> Result<(), SecretStoreError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if let Some(waiting) = &self.waiting {
                let (done, cancelled) = mpsc::channel();
                cancel.on_cancel(move || {
                    let _ = done.send(());
                });
                waiting.send(cancel.clone()).unwrap();
                cancelled.recv().unwrap();
                return Err(SecretStoreError::UserCanceled);
            }
            Err(self.error.clone().unwrap())
        }
        fn get(&self, _: &str, _: &str, _: &SecretCancel) -> Result<Option<Vec<u8>>, SecretStoreError> {
            panic!("a backend's bug");
        }
        fn delete(&self, _: &str, _: &str, _: &SecretCancel) -> Result<bool, SecretStoreError> {
            Err(self.error.clone().unwrap())
        }
    }

    #[test]
    fn the_platforms_errors_and_failures_reach_the_caller() {
        let failing = Arc::new(Failing { error: Some(SecretStoreError::Locked), waiting: None, calls: 0.into() });
        let store = SecretStore::new().with_backend(failing.clone());
        assert_eq!(block_on(store.set("k", b"v")), Err(SecretStoreError::Locked));
        assert_eq!(block_on(store.delete("k")), Err(SecretStoreError::Locked));
        // (a panic of the backend's fails its operation; the worker goes on)
        assert!(matches!(block_on(store.get("k")), Err(SecretStoreError::Platform(_))));
        assert_eq!(block_on(store.set("k", b"v")), Err(SecretStoreError::Locked));
        assert_eq!(failing.calls.load(Ordering::SeqCst), 2);
        let unavailable = SecretStoreError::Unavailable("no Secret Service".into());
        assert!(unavailable.is_unavailable());
        assert_eq!(unavailable.to_string(), "no secret store: no Secret Service");
        assert!(SecretStoreError::UserCanceled.is_user_canceled());
    }

    #[test]
    fn a_cancelled_coroutine_cancels_its_operation() {
        let (waiting, waits) = mpsc::channel();
        let failing = Arc::new(Failing { error: None, waiting: Some(waiting), calls: 0.into() });
        let store = SecretStore::new().with_backend(failing);
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        let mut set = Box::pin(store.set("k", b"v"));
        assert!(set.as_mut().poll(&mut cx).is_pending());
        let token = waits.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(!token.is_cancelled());
        drop(set);
        assert!(token.is_cancelled());
        // (the worker is free again)
        let other = SecretStore::new().with_backend(Arc::new(MemorySecretBackend::new()));
        block_on(other.set("k", b"v")).unwrap();
    }

    #[test]
    fn without_a_platform_store_there_is_none() {
        // (no test of this crate sets the global backend)
        let store = SecretStore::new();
        assert!(!store.is_supported());
        assert_eq!(store.service(), "");
        assert!(matches!(block_on(store.get("k")), Err(SecretStoreError::Unavailable(_))));
    }
}
