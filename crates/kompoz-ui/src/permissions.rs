//! (stage 19) Run-time permissions, as Android has them, on every platform: whether the app holds a permission
//! ([`Permissions::status`]), asking the user for one or several at once and waiting for the answer
//! ([`Permissions::request`], suspending), and the system's settings page of the app where only the user can change
//! one ([`Permissions::open_app_settings`]). In a composable, Accompanist's way: [`remember_permission_state`] and
//! [`remember_multiple_permissions_state`] give a state whose status is read (and followed as the app comes back to
//! the foreground: the user may have changed it in the settings meanwhile) and whose request is launched from an event
//! handler, the answer told to a callback.
//!
//! ```text
//! val camera = rememberPermissionState(Manifest.permission.CAMERA) { granted -> … }
//! when {
//!     camera.status.isGranted -> CameraPreview()
//!     camera.status.shouldShowRationale -> Rationale(onOk = { camera.launchPermissionRequest() })
//!     else -> Button(onClick = { camera.launchPermissionRequest() }) { Text("Allow the camera") }
//! }
//! ```
//!
//! A permission is named as Android's manifest names it ([`ManifestPermission`]'s constants, or any other string:
//! an app's own permission, a newer Android's). "All files access" (`MANAGE_EXTERNAL_STORAGE`) is one of them, though
//! Android asks no question for it: its request opens the system's settings page for the app, and its answer is what
//! the user left there as they come back ([`Permissions::request_all_files_access`]).
//!
//! What a platform does is its [`PlatformPermissions`] (set as it starts: [`set_permissions_backend`]). Android: the
//! framework's run-time permissions (`checkSelfPermission`, `requestPermissions` from a transparent activity of
//! KompozR's, `shouldShowRequestPermissionRationale`, the first answer remembered to tell "not asked yet" from "denied
//! for good"); a permission the app's manifest doesn't declare is [`PermissionStatus::Unavailable`] (the log says
//! why). The camera's and the notifications' permissions are asked this same way. Elsewhere a desktop app has the
//! user's own rights: what Android asks for is granted there, but for what the platform asks itself — the camera
//! (macOS: AVFoundation's authorization: the KompozR library kompoz-camera's [`PermissionProvider`]), the
//! notifications (macOS, the web: as [`NotificationManager`](crate::notifications::NotificationManager)'s), all files
//! access (macOS: Full Disk Access, its pane of the System Settings). A test sets a [`FakePermissions`]. See
//! docs/limits.md.
//!
//! (stage 20) A KompozR library whose platform part decides a permission on a desktop sets its
//! [`PermissionProvider`] ([`set_permission_provider`]); without one such a permission is unavailable there.

use crate::platform::PlatformHandle;
use kompoz_runtime::kt::KtMap;
use kompoz_runtime::{
    KompozitionLocal, KotlinProperties, MutableState, RememberObserver, SideEffect, kompozable, mutable_state_of,
    remember,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::task::{Poll, Waker};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether the app holds a permission (Accompanist's `PermissionStatus`, with what Android tells apart besides).
///
/// Kotlin: `PermissionStatus`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum PermissionStatus {
    /// It does.
    Granted,
    /// The user wasn't asked yet: a request asks.
    #[default]
    NotDetermined,
    /// The user said no, and may be asked again; the system suggests saying why first (Android's
    /// `shouldShowRequestPermissionRationale`).
    Denied,
    /// The user said no for good (twice, or "don't ask again"), or a policy did: a request asks nothing, only the
    /// system's settings can grant it ([`Permissions::open_app_settings`]).
    DeniedPermanently,
    /// It can't be had here: the app's manifest doesn't declare it, the platform doesn't know it, or there is nothing
    /// it is for (no camera).
    Unavailable,
}

impl PermissionStatus {
    /// Whether the app holds it (Accompanist's `isGranted`).
    pub fn is_granted(&self) -> bool {
        *self == PermissionStatus::Granted
    }

    /// Whether the system suggests telling the user why before asking again (Accompanist's `shouldShowRationale`).
    pub fn should_show_rationale(&self) -> bool {
        *self == PermissionStatus::Denied
    }

    /// Whether only the system's settings can grant it now.
    pub fn is_permanently_denied(&self) -> bool {
        *self == PermissionStatus::DeniedPermanently
    }

    /// Whether a request would ask the user (not granted, not denied for good, not unavailable).
    pub fn can_request(&self) -> bool {
        matches!(self, PermissionStatus::NotDetermined | PermissionStatus::Denied)
    }
}

/// The names of Android's permissions (`android.Manifest.permission`) that apps ask for at run time, and all files
/// access. Any other name is taken too: these are for convenience.
///
/// Kotlin: `Manifest.permission`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ManifestPermission;

impl ManifestPermission {
    pub const CAMERA: &'static str = "android.permission.CAMERA";
    pub const RECORD_AUDIO: &'static str = "android.permission.RECORD_AUDIO";
    /// The notifications (Android 13; granted before it, where the app's notifications are on).
    pub const POST_NOTIFICATIONS: &'static str = "android.permission.POST_NOTIFICATIONS";
    pub const READ_EXTERNAL_STORAGE: &'static str = "android.permission.READ_EXTERNAL_STORAGE";
    pub const WRITE_EXTERNAL_STORAGE: &'static str = "android.permission.WRITE_EXTERNAL_STORAGE";
    /// All files access (Android 11): granted in the system's settings, not asked (see
    /// [`Permissions::request_all_files_access`]); on Android 10, the storage permissions are asked for it.
    pub const MANAGE_EXTERNAL_STORAGE: &'static str = "android.permission.MANAGE_EXTERNAL_STORAGE";
    pub const READ_MEDIA_IMAGES: &'static str = "android.permission.READ_MEDIA_IMAGES";
    pub const READ_MEDIA_VIDEO: &'static str = "android.permission.READ_MEDIA_VIDEO";
    pub const READ_MEDIA_AUDIO: &'static str = "android.permission.READ_MEDIA_AUDIO";
    pub const READ_MEDIA_VISUAL_USER_SELECTED: &'static str = "android.permission.READ_MEDIA_VISUAL_USER_SELECTED";
    pub const ACCESS_MEDIA_LOCATION: &'static str = "android.permission.ACCESS_MEDIA_LOCATION";
    pub const ACCESS_FINE_LOCATION: &'static str = "android.permission.ACCESS_FINE_LOCATION";
    pub const ACCESS_COARSE_LOCATION: &'static str = "android.permission.ACCESS_COARSE_LOCATION";
    pub const ACCESS_BACKGROUND_LOCATION: &'static str = "android.permission.ACCESS_BACKGROUND_LOCATION";
    pub const NEARBY_WIFI_DEVICES: &'static str = "android.permission.NEARBY_WIFI_DEVICES";
    pub const BLUETOOTH_CONNECT: &'static str = "android.permission.BLUETOOTH_CONNECT";
    pub const BLUETOOTH_SCAN: &'static str = "android.permission.BLUETOOTH_SCAN";
    pub const BLUETOOTH_ADVERTISE: &'static str = "android.permission.BLUETOOTH_ADVERTISE";
    pub const READ_CONTACTS: &'static str = "android.permission.READ_CONTACTS";
    pub const WRITE_CONTACTS: &'static str = "android.permission.WRITE_CONTACTS";
    pub const READ_CALENDAR: &'static str = "android.permission.READ_CALENDAR";
    pub const WRITE_CALENDAR: &'static str = "android.permission.WRITE_CALENDAR";
    pub const READ_PHONE_STATE: &'static str = "android.permission.READ_PHONE_STATE";
    pub const CALL_PHONE: &'static str = "android.permission.CALL_PHONE";
    pub const SEND_SMS: &'static str = "android.permission.SEND_SMS";
    pub const BODY_SENSORS: &'static str = "android.permission.BODY_SENSORS";
    pub const ACTIVITY_RECOGNITION: &'static str = "android.permission.ACTIVITY_RECOGNITION";
}

/// Where a platform's answer to a request goes: given once, from any thread, the status of each permission asked in
/// the order they were (none: the request was interrupted — the statuses are read again). Dropped without one, as
/// none.
pub struct PermissionAnswer(Option<Box<dyn FnOnce(Option<Vec<PermissionStatus>>) + Send>>);

impl PermissionAnswer {
    pub fn new(send: impl FnOnce(Option<Vec<PermissionStatus>>) + Send + 'static) -> PermissionAnswer {
        PermissionAnswer(Some(Box::new(send)))
    }

    /// The statuses after the request, in the order of the permissions asked.
    pub fn give(mut self, statuses: Vec<PermissionStatus>) {
        if let Some(send) = self.0.take() {
            send(Some(statuses));
        }
    }

    /// Nothing decided (the request interrupted): the statuses are read again.
    pub fn interrupted(mut self) {
        if let Some(send) = self.0.take() {
            send(None);
        }
    }
}

impl Drop for PermissionAnswer {
    fn drop(&mut self) {
        if let Some(send) = self.0.take() {
            send(None);
        }
    }
}

impl fmt::Debug for PermissionAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PermissionAnswer")
    }
}

/// A platform's run-time permissions: the process's, called from any thread (its answers too).
pub trait PlatformPermissions: Send + Sync {
    /// Whether the platform decides `permission` (the rest are a desktop's: granted, or the camera's and the
    /// notifications' own). Android's decides them all.
    fn handles(&self, permission: &str) -> bool {
        let _ = permission;
        true
    }
    /// Whether the app holds it.
    fn status(&self, permission: &str) -> PermissionStatus;
    /// Asks the user for `permissions` (all of them [`handles`](Self::handles)), the answer given once the user has
    /// answered (or come back from the settings page all files access is granted in). Where nothing can be asked
    /// (no activity to ask from), at once with the statuses now.
    fn request(&self, permissions: &[String], answer: PermissionAnswer) {
        answer.give(permissions.iter().map(|p| self.status(p)).collect());
    }
    /// Opens the system's settings page of the app (where its permissions are changed): whether it could; `closed`
    /// called as the user comes back from it (where the platform can tell; else as the app is resumed).
    fn open_app_settings(&self, closed: Box<dyn FnOnce() + Send>) -> bool {
        drop(closed);
        false
    }
}

static BACKEND: RwLock<Option<Arc<dyn PlatformPermissions>>> = RwLock::new(None);

/// The platform's permissions (set as it starts; a test's).
pub fn set_permissions_backend(backend: Option<Arc<dyn PlatformPermissions>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The platform's permissions, if it set them.
pub fn permissions_backend() -> Option<Arc<dyn PlatformPermissions>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

// ---- A library's permissions on a desktop (stage 20) ----

/// (stage 20) A permission that a KompozR library's platform part decides where the platform's
/// [`PlatformPermissions`] doesn't (a desktop's camera: kompoz-camera's), on the UI thread.
pub trait PermissionProvider {
    /// Whether the app holds it.
    fn status(&self) -> PermissionStatus;
    /// Asks the user (the system's dialog), `done` given the answer on the UI thread; where nothing can be asked, at
    /// once with [`status`](Self::status)'s.
    fn request(&self, done: Box<dyn FnOnce(PermissionStatus)>) {
        done(self.status());
    }
    /// Opens the system's settings where it is changed: whether it could.
    fn open_settings(&self) -> bool {
        false
    }
}

kompoz_runtime::tls::thread_local! {
    /// The libraries' providers by permission (the UI thread's).
    static PROVIDERS: RefCell<Vec<(String, Rc<dyn PermissionProvider>)>> = const { RefCell::new(Vec::new()) };
}

/// (stage 20) `provider` decides `permission` on this thread (the UI thread) where the platform's permissions don't
/// (none: no longer).
pub fn set_permission_provider(permission: &str, provider: Option<Rc<dyn PermissionProvider>>) {
    PROVIDERS.with(|p| {
        let mut providers = p.borrow_mut();
        providers.retain(|(name, _)| name != permission);
        if let Some(provider) = provider {
            providers.push((permission.to_string(), provider));
        }
    });
}

/// The provider of `permission` on this thread, if a library set one.
pub fn permission_provider(permission: &str) -> Option<Rc<dyn PermissionProvider>> {
    PROVIDERS.with(|p| p.borrow().iter().find(|(name, _)| name == permission).map(|(_, provider)| provider.clone()))
}

// ---- The app coming back (what a settings page's answer waits for, what the states read again at) ----

/// What waits for the app to be resumed (from any thread).
static ON_RESUME: Mutex<Vec<Box<dyn FnOnce() + Send>>> = Mutex::new(Vec::new());

kompoz_runtime::tls::thread_local! {
    /// The permission states composed (the UI thread's): read again as the app is resumed.
    static STATES: RefCell<Vec<Weak<dyn Fn()>>> = const { RefCell::new(Vec::new()) };
}

/// `f` called the next time the app is resumed (its lifecycle `RESUMED`: back from another app, from the system's
/// settings): what a platform that can't tell when its settings page closes answers with.
pub fn when_app_resumes(f: impl FnOnce() + Send + 'static) {
    lock(&ON_RESUME).push(Box::new(f));
}

/// The app was resumed (the host's lifecycle moved to `RESUMED`): what waited for it told, the permission states read
/// again.
pub fn app_resumed() {
    let waiting = std::mem::take(&mut *lock(&ON_RESUME));
    for f in waiting {
        f();
    }
    let states: Vec<Rc<dyn Fn()>> = STATES.with(|s| {
        let mut s = s.borrow_mut();
        s.retain(|w| w.strong_count() > 0);
        s.iter().filter_map(Weak::upgrade).collect()
    });
    for refresh in states {
        refresh();
    }
}

/// A value given once from any thread, awaited on the UI thread.
struct Once<T>(Arc<Mutex<(Option<T>, Option<Waker>)>>);

impl<T: Send + 'static> Once<T> {
    fn new() -> Once<T> {
        Once(Arc::new(Mutex::new((None, None))))
    }

    fn sender(&self) -> impl FnOnce(T) + Send + 'static {
        let shared = self.0.clone();
        move |value| {
            let waker = {
                let mut s = lock(&shared);
                s.0 = Some(value);
                s.1.take()
            };
            if let Some(w) = waker {
                w.wake();
            }
        }
    }

    async fn wait(self) -> T {
        std::future::poll_fn(move |cx| {
            let mut s = lock(&self.0);
            match s.0.take() {
                Some(v) => Poll::Ready(v),
                None => {
                    s.1 = Some(cx.waker().clone());
                    Poll::Pending
                }
            }
        })
        .await
    }
}

// ---- The handle ----

/// The app's run-time permissions ([`LocalPermissions`]'s): what the platform's backend decides, the rest a
/// desktop's (see the module's text). From the UI thread.
#[derive(Clone, Default)]
pub struct Permissions {
    pub(crate) platform: PlatformHandle,
    backend: Option<Arc<dyn PlatformPermissions>>,
}

impl PartialEq for Permissions {
    fn eq(&self, other: &Self) -> bool {
        self.platform == other.platform
            && match (&self.backend, &other.backend) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
    }
}

impl fmt::Debug for Permissions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Permissions").field("platform_backend", &self.backend().is_some()).finish()
    }
}

/// A desktop's (or a host's without a backend) answer for a permission, as a library's provider or the platform's
/// notifications say, else granted.
enum Desktop {
    /// A library's ([`PermissionProvider`]).
    Provided(Rc<dyn PermissionProvider>),
    /// One that a library decides, which isn't there: unavailable.
    Unprovided,
    Notifications,
    Granted,
}

fn desktop_kind(permission: &str) -> Desktop {
    if let Some(provider) = permission_provider(permission) {
        return Desktop::Provided(provider);
    }
    match permission {
        ManifestPermission::CAMERA => Desktop::Unprovided,
        ManifestPermission::POST_NOTIFICATIONS => Desktop::Notifications,
        _ => Desktop::Granted,
    }
}

impl Permissions {
    /// The platform's permissions, through `platform` (a host's callbacks: its camera, its notifications).
    pub(crate) fn new(platform: PlatformHandle) -> Permissions {
        Permissions { platform, backend: None }
    }

    /// These permissions decided by `backend` (a test's), not the platform's.
    pub fn with_backend(mut self, backend: Arc<dyn PlatformPermissions>) -> Permissions {
        self.backend = Some(backend);
        self
    }

    fn backend(&self) -> Option<Arc<dyn PlatformPermissions>> {
        self.backend.clone().or_else(permissions_backend)
    }

    fn handled(&self, permission: &str) -> Option<Arc<dyn PlatformPermissions>> {
        self.backend().filter(|b| b.handles(permission))
    }

    /// Whether the app holds `permission` (Android's `checkSelfPermission`, with why not).
    pub fn status(&self, permission: &str) -> PermissionStatus {
        if let Some(b) = self.handled(permission) {
            return b.status(permission);
        }
        match desktop_kind(permission) {
            Desktop::Provided(provider) => provider.status(),
            Desktop::Unprovided => PermissionStatus::Unavailable,
            Desktop::Notifications => match self.platform.get().notifications() {
                Some(n) if n.are_notifications_enabled() => PermissionStatus::Granted,
                Some(_) => PermissionStatus::NotDetermined,
                None => PermissionStatus::Unavailable,
            },
            Desktop::Granted => PermissionStatus::Granted,
        }
    }

    /// Whether the app holds every one of `permissions`.
    pub fn all_granted(&self, permissions: &[String]) -> bool {
        permissions.iter().all(|p| self.status(p).is_granted())
    }

    /// Asks the user for `permission` and waits for the answer: its status then.
    pub async fn request_permission(&self, permission: impl Into<String>) -> PermissionStatus {
        let permission = permission.into();
        self.request(vec![permission]).await.into_iter().next().unwrap_or(PermissionStatus::Unavailable)
    }

    /// Asks the user for `permissions` at once (one system dialog after another, as Android shows them) and waits
    /// for the answers: each one's status then, in their order. What is granted, unavailable or denied for good isn't
    /// asked (its status is given as it is). All files access among them opens its settings page after the others
    /// were asked.
    pub async fn request(&self, permissions: Vec<String>) -> Vec<PermissionStatus> {
        let mut statuses: Vec<PermissionStatus> = permissions.iter().map(|p| self.status(p)).collect();
        // The platform's, in one request.
        let backend = self.backend();
        let theirs: Vec<usize> = (0..permissions.len())
            .filter(|&i| statuses[i].can_request() || is_all_files(&permissions[i]) && !statuses[i].is_granted())
            .filter(|&i| backend.as_ref().is_some_and(|b| b.handles(&permissions[i])))
            .collect();
        if let Some(b) = backend.filter(|_| !theirs.is_empty()) {
            let asked: Vec<String> = theirs.iter().map(|&i| permissions[i].clone()).collect();
            let answer = Once::<Option<Vec<PermissionStatus>>>::new();
            b.request(&asked, PermissionAnswer::new(answer.sender()));
            let answered = answer.wait().await;
            for (k, &i) in theirs.iter().enumerate() {
                statuses[i] = match &answered {
                    Some(given) => given.get(k).copied().unwrap_or_else(|| b.status(&permissions[i])),
                    None => b.status(&permissions[i]),
                };
            }
        }
        // A desktop's own: a library's (the camera's), the notifications'.
        for (i, p) in permissions.iter().enumerate() {
            if self.handled(p).is_some() || statuses[i].is_granted() {
                continue;
            }
            match desktop_kind(p) {
                Desktop::Provided(provider) => {
                    let answer = Once::<PermissionStatus>::new();
                    let send = answer.sender();
                    provider.request(Box::new(send));
                    statuses[i] = answer.wait().await;
                }
                Desktop::Unprovided => {}
                Desktop::Notifications => {
                    let n = crate::notifications::NotificationManager(self.platform.clone());
                    if n.is_available() {
                        let allowed = n.request_permission().await;
                        statuses[i] = if allowed { PermissionStatus::Granted } else { PermissionStatus::Denied };
                    }
                }
                Desktop::Granted => {}
            }
        }
        statuses
    }

    /// Opens the system's settings page of the app, where the user changes its permissions (Android's app details,
    /// macOS's Privacy & Security): whether it could. The states composed read theirs again as the app comes back.
    pub fn open_app_settings(&self) -> bool {
        match self.backend() {
            Some(b) => b.open_app_settings(Box::new(|| {})),
            None => PROVIDERS.with(|p| p.borrow().clone()).iter().any(|(_, provider)| provider.open_settings()),
        }
    }

    /// Opens the system's settings page of the app and waits for the user to come back from it (Android: the page
    /// closed; elsewhere, the app resumed): whether it opened.
    pub async fn open_app_settings_and_wait(&self) -> bool {
        let Some(b) = self.backend() else { return self.open_app_settings() };
        let closed = Once::<()>::new();
        let send = closed.sender();
        if !b.open_app_settings(Box::new(move || send(()))) {
            return false;
        }
        closed.wait().await;
        true
    }

    /// Whether the app has all files access (Android 11's `Environment.isExternalStorageManager()`; Android 10: the
    /// storage permissions; macOS: Full Disk Access; Linux, Windows: the user's own rights, granted).
    pub fn is_external_storage_manager(&self) -> bool {
        self.status(ManifestPermission::MANAGE_EXTERNAL_STORAGE).is_granted()
    }

    /// Sends the user to the system's settings page where all files access is granted to the app (Android 11's
    /// `ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION`; macOS's Full Disk Access pane) and waits for them to come
    /// back: whether the app has it then. Granted already (or where it is the user's own right), at once.
    pub async fn request_all_files_access(&self) -> bool {
        self.request_permission(ManifestPermission::MANAGE_EXTERNAL_STORAGE).await.is_granted()
    }
}

fn is_all_files(permission: &str) -> bool {
    permission == ManifestPermission::MANAGE_EXTERNAL_STORAGE
}

/// The app's run-time permissions: the host's platform's.
pub static LocalPermissions: KompozitionLocal<Permissions> = KompozitionLocal::new_static(Permissions::default);

// ---- The states (Accompanist's) ----

/// A permission's state (Accompanist's `PermissionState`): its status, read again after a request and as the app is
/// resumed, and its request launched from an event handler.
#[derive(Clone, KotlinProperties)]
pub struct PermissionState {
    /// The permission's name.
    pub permission: String,
    status: MutableState<PermissionStatus>,
    launch: Rc<dyn Fn()>,
}

impl PartialEq for PermissionState {
    fn eq(&self, other: &Self) -> bool {
        self.permission == other.permission && self.status == other.status && Rc::ptr_eq(&self.launch, &other.launch)
    }
}

impl fmt::Debug for PermissionState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PermissionState({}, {:?})", self.permission, self.status.peek())
    }
}

impl PermissionState {
    /// Its status now (a state: what reads it is told when it changes).
    pub fn status(&self) -> PermissionStatus {
        self.status.get()
    }

    /// Asks the user for it (the system's dialog; all files access: its settings page); the state's callback is told
    /// the answer. From an event handler (Accompanist's `launchPermissionRequest`).
    pub fn launch_permission_request(&self) {
        (self.launch)();
    }
}

/// Several permissions' state (Accompanist's `MultiplePermissionsState`): each one's, and their request together.
#[derive(Clone, KotlinProperties)]
pub struct MultiplePermissionsState {
    /// Each permission's state, in the order they were given.
    pub permissions: Vec<PermissionState>,
    launch: Rc<dyn Fn()>,
}

impl PartialEq for MultiplePermissionsState {
    fn eq(&self, other: &Self) -> bool {
        self.permissions == other.permissions && Rc::ptr_eq(&self.launch, &other.launch)
    }
}

impl fmt::Debug for MultiplePermissionsState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(&self.permissions).finish()
    }
}

impl MultiplePermissionsState {
    /// The states of those not granted (Accompanist's `revokedPermissions`).
    pub fn revoked_permissions(&self) -> Vec<PermissionState> {
        self.permissions.iter().filter(|p| !p.status().is_granted()).cloned().collect()
    }

    /// Whether every one is granted (Accompanist's `allPermissionsGranted`).
    pub fn all_permissions_granted(&self) -> bool {
        self.permissions.iter().all(|p| p.status().is_granted())
    }

    /// Whether the system suggests telling the user why for any of them (Accompanist's `shouldShowRationale`).
    pub fn should_show_rationale(&self) -> bool {
        self.permissions.iter().any(|p| p.status().should_show_rationale())
    }

    /// Asks the user for those not granted, together; the state's callback is told the answers (Accompanist's
    /// `launchMultiplePermissionRequest`).
    pub fn launch_multiple_permission_request(&self) {
        (self.launch)();
    }
}

/// What reads a state's statuses again, registered while it is composed.
struct Refresher(Rc<dyn Fn()>);

impl RememberObserver for Refresher {
    fn on_remembered(&self) {
        let weak = Rc::downgrade(&self.0);
        STATES.with(|s| s.borrow_mut().push(weak));
    }
    fn on_forgotten(&self) {
        let me = Rc::as_ptr(&self.0) as *const ();
        STATES.with(|s| s.borrow_mut().retain(|w| w.as_ptr() as *const () != me));
    }
    fn on_abandoned(&self) {
        self.on_forgotten();
    }
}

/// The statuses of `permissions` as states, read again after each request and as the app is resumed, and their
/// request: the core of both remembered states.
#[kompozable]
fn remember_statuses(
    permissions: Vec<String>,
    on_result: Rc<dyn Fn(Vec<(String, PermissionStatus)>)>,
) -> (Vec<MutableState<PermissionStatus>>, Rc<dyn Fn()>) {
    let handle = LocalPermissions.current();
    let current_on_result: Rc<RefCell<Rc<dyn Fn(Vec<(String, PermissionStatus)>)>>> =
        remember(|| Rc::new(RefCell::new(Rc::new(|_| {}) as Rc<dyn Fn(Vec<(String, PermissionStatus)>)>)));
    let c = current_on_result.clone();
    SideEffect(move || *c.borrow_mut() = on_result.clone());
    let key = permissions.clone();
    let (h, p) = (handle.clone(), permissions.clone());
    let states: Rc<Vec<MutableState<PermissionStatus>>> = kompoz_runtime::remember_keyed((key.clone(),), move || {
        Rc::new(p.iter().map(|perm| mutable_state_of(h.status(perm))).collect())
    });
    let (h, p, s) = (handle.clone(), permissions.clone(), states.clone());
    let refresh: Rc<dyn Fn()> = Rc::new(move || {
        for (state, perm) in s.iter().zip(&p) {
            state.set(h.status(perm));
        }
    });
    let r = refresh.clone();
    let _ = kompoz_runtime::remember_observer_keyed((key.clone(),), move || Refresher(r));
    let scope = kompoz_coroutines::remember_coroutine_scope();
    let (s, p) = (states.clone(), permissions.clone());
    let launch: Rc<dyn Fn()> = Rc::new(move || {
        let (handle, states, permissions, told) = (handle.clone(), s.clone(), p.clone(), current_on_result.clone());
        scope.launch(async move {
            let asked: Vec<String> =
                permissions.iter().filter(|perm| !handle.status(perm).is_granted()).cloned().collect();
            let answers = handle.request(asked.clone()).await;
            for (state, perm) in states.iter().zip(&permissions) {
                state.set(handle.status(perm));
            }
            let result: Vec<(String, PermissionStatus)> = asked.into_iter().zip(answers).collect();
            let f = told.borrow().clone();
            f(result);
        });
    });
    (states.to_vec(), launch)
}

/// A permission's state remembered where it is called (Accompanist's `rememberPermissionState`): its status, read
/// again after a request and as the app comes back to the foreground; `on_permission_result` told whether the user
/// granted it after each request.
#[kompozable]
pub fn remember_permission_state(
    permission: String,
    #[default(|_| {})] on_permission_result: impl Fn(bool) + 'static,
) -> PermissionState {
    let told: Rc<dyn Fn(Vec<(String, PermissionStatus)>)> = Rc::new(move |result: Vec<(String, PermissionStatus)>| {
        on_permission_result(result.first().is_none_or(|(_, s)| s.is_granted()))
    });
    let (states, launch) = remember_statuses(vec![permission.clone()], told);
    PermissionState { permission, status: states[0].clone(), launch }
}

/// Several permissions' state remembered where it is called (Accompanist's `rememberMultiplePermissionsState`): each
/// one's status, read again after a request and as the app comes back to the foreground; `on_permissions_result`
/// told, after each request, whether the user granted each of those asked.
#[kompozable]
pub fn remember_multiple_permissions_state(
    permissions: Vec<String>,
    #[default(|_| {})] on_permissions_result: impl Fn(KtMap<String, bool>) + 'static,
) -> MultiplePermissionsState {
    let told: Rc<dyn Fn(Vec<(String, PermissionStatus)>)> = Rc::new(move |result: Vec<(String, PermissionStatus)>| {
        on_permissions_result(kompoz_runtime::kt::map_of(result.into_iter().map(|(p, s)| (p, s.is_granted()))))
    });
    let (states, launch) = remember_statuses(permissions.clone(), told);
    let handle = LocalPermissions.current();
    let scope = kompoz_coroutines::remember_coroutine_scope();
    let one = |(permission, status): (String, MutableState<PermissionStatus>)| {
        let (h, p, s, scope) = (handle.clone(), permission.clone(), status.clone(), scope.clone());
        // (one of them asked alone: its state's own request)
        let launch: Rc<dyn Fn()> = Rc::new(move || {
            let (h, p, s) = (h.clone(), p.clone(), s.clone());
            scope.launch(async move {
                h.request_permission(p.clone()).await;
                s.set(h.status(&p));
            });
        });
        PermissionState { permission, status, launch }
    };
    let permissions = permissions.into_iter().zip(states).map(one).collect();
    MultiplePermissionsState { permissions, launch }
}

// ---- A test's permissions ----

/// Permissions a test decides (and a headless host's, where a test sets them): each one's status, and how the user
/// answers a request (`grant`, else deny; denied twice: for good). What it was asked is written down.
#[derive(Default)]
pub struct FakePermissions {
    inner: Mutex<FakeInner>,
}

#[derive(Default)]
struct FakeInner {
    statuses: HashMap<String, PermissionStatus>,
    /// How the user answers each permission's request (none: as `grant_all`).
    answers: HashMap<String, bool>,
    grant_all: bool,
    /// The default status of a permission not set.
    default: Option<PermissionStatus>,
    log: Vec<String>,
    settings_opened: usize,
}

impl FakePermissions {
    /// Nothing granted yet, every request granted.
    pub fn new() -> FakePermissions {
        let f = FakePermissions::default();
        lock(&f.inner).grant_all = true;
        f
    }

    /// `permission`'s status now.
    pub fn set_status(&self, permission: &str, status: PermissionStatus) {
        lock(&self.inner).statuses.insert(permission.to_string(), status);
    }

    /// The status of the permissions not set (not determined by default).
    pub fn set_default_status(&self, status: PermissionStatus) {
        lock(&self.inner).default = Some(status);
    }

    /// How the user answers `permission`'s request.
    pub fn answer(&self, permission: &str, grant: bool) {
        lock(&self.inner).answers.insert(permission.to_string(), grant);
    }

    /// How the user answers the requests of those not set with [`answer`](Self::answer).
    pub fn answer_all(&self, grant: bool) {
        lock(&self.inner).grant_all = grant;
    }

    /// What it was asked since the last call: `request a b`, `settings`.
    pub fn take_log(&self) -> Vec<String> {
        std::mem::take(&mut lock(&self.inner).log)
    }

    /// How many times the settings page was opened.
    pub fn settings_opened(&self) -> usize {
        lock(&self.inner).settings_opened
    }
}

impl PlatformPermissions for FakePermissions {
    fn status(&self, permission: &str) -> PermissionStatus {
        let inner = lock(&self.inner);
        inner.statuses.get(permission).copied().or(inner.default).unwrap_or_default()
    }

    fn request(&self, permissions: &[String], answer: PermissionAnswer) {
        let statuses = {
            let mut inner = lock(&self.inner);
            inner.log.push(format!("request {}", permissions.join(" ")));
            let mut statuses = Vec::new();
            for p in permissions {
                let now = inner.statuses.get(p).copied().or(inner.default).unwrap_or_default();
                let after = if !now.can_request() && !(is_all_files(p) && !now.is_granted()) {
                    now
                } else if inner.answers.get(p).copied().unwrap_or(inner.grant_all) {
                    PermissionStatus::Granted
                } else if now == PermissionStatus::Denied || is_all_files(p) {
                    // (a second no is for good, as Android 11's; all files access is a switch left off)
                    if is_all_files(p) { PermissionStatus::Denied } else { PermissionStatus::DeniedPermanently }
                } else {
                    PermissionStatus::Denied
                };
                inner.statuses.insert(p.clone(), after);
                statuses.push(after);
            }
            statuses
        };
        answer.give(statuses);
    }

    fn open_app_settings(&self, closed: Box<dyn FnOnce() + Send>) -> bool {
        {
            let mut inner = lock(&self.inner);
            inner.log.push("settings".into());
            inner.settings_opened += 1;
        }
        closed();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_say_what_they_allow() {
        assert!(PermissionStatus::Granted.is_granted());
        assert!(PermissionStatus::Denied.should_show_rationale());
        assert!(PermissionStatus::DeniedPermanently.is_permanently_denied());
        assert!(PermissionStatus::NotDetermined.can_request() && PermissionStatus::Denied.can_request());
        assert!(!PermissionStatus::Unavailable.can_request() && !PermissionStatus::DeniedPermanently.can_request());
    }

    #[test]
    fn a_fake_answers_as_android_does() {
        let fake = FakePermissions::new();
        fake.answer(ManifestPermission::CAMERA, false);
        let got: Arc<Mutex<Vec<Option<Vec<PermissionStatus>>>>> = Arc::default();
        let ask = |p: &[&str]| {
            let g = got.clone();
            let list: Vec<String> = p.iter().map(|s| s.to_string()).collect();
            fake.request(&list, PermissionAnswer::new(move |a| lock(&g).push(a)));
        };
        ask(&[ManifestPermission::CAMERA, ManifestPermission::RECORD_AUDIO]);
        ask(&[ManifestPermission::CAMERA]);
        ask(&[ManifestPermission::CAMERA]);
        let got = lock(&got).clone();
        use PermissionStatus::*;
        assert_eq!(got[0], Some(vec![Denied, Granted]));
        assert_eq!(got[1], Some(vec![DeniedPermanently]));
        assert_eq!(got[2], Some(vec![DeniedPermanently]), "(not asked again)");
        assert_eq!(fake.take_log().len(), 3);
        // Dropped without an answer: none.
        let none: Arc<Mutex<Option<Option<Vec<PermissionStatus>>>>> = Arc::default();
        let n = none.clone();
        drop(PermissionAnswer::new(move |a| *lock(&n) = Some(a)));
        assert_eq!(*lock(&none), Some(None));
    }

    #[test]
    fn what_waits_for_the_app_resumed_is_told_once() {
        let told: Arc<Mutex<usize>> = Arc::default();
        let t = told.clone();
        when_app_resumes(move || *lock(&t) += 1);
        app_resumed();
        app_resumed();
        assert_eq!(*lock(&told), 1);
    }
}
