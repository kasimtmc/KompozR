//! (stage 19) The app's own notifications, as Android's `NotificationManagerCompat` has them, on every platform:
//! [`LocalNotificationManager`]'s [`NotificationManager`] shows a [`Notification`] under an id of the app's
//! ([`notify`](NotificationManager::notify): a second one under the same id updates it in place), takes it away
//! ([`cancel`](NotificationManager::cancel)), makes the app's channels ([`NotificationChannel`]), tells whether the
//! user lets the app notify and asks them ([`request_permission`](NotificationManager::request_permission),
//! suspending). A notification is Compose Desktop's (its title, its text, its type) with what Android's has besides:
//! buttons ([`NotificationAction`]), a progress bar ([`NotificationProgress`]), a channel, whether the user can
//! swipe it away (`ongoing`), and (stage 20) its own picture (`large_icon`, Android's `setLargeIcon`). Each shows the
//! app's own icon, with nothing to set: on Linux the one it is installed under (its id: the desktop entry and the
//! hicolor icons `kompoz package linux` installs; run from its build folder, the app's icon: its own, else its
//! window's, else its tray icon's), on Windows its package's or its AppUserModelID's, on macOS its bundle's, on Android its `dev.kompozr.notification_icon`, on the
//! web the page's.
//!
//! What the user does with a notification of the app's (a button, or the notification itself clicked) comes to the
//! [`NotificationActionHandler`] composed last, as a [`NotificationActionEvent`] (waiting there until one is composed).
//! (stage 19) A button pressed while none is composed — on Android with the app's UI closed, its process started for
//! the button — goes to the background handler where the app set one
//! ([`set_background_notification_action_handler`]); the notification itself clicked opens the app and waits for its
//! handler.
//!
//! A long job ([`start_foreground_job`](NotificationManager::start_foreground_job)): work on a thread of its own,
//! shown by an ongoing notification with its progress and a Cancel button that cancels it; on Android a foreground
//! service (`dataSync`, or `shortService`) for as long as it runs, so that the system lets the app's process run while
//! the user is elsewhere. (stage 19) Or a coroutine of the UI thread's
//! ([`launch_foreground_job`](NotificationManager::launch_foreground_job)), its waits suspensions: the web's way to a
//! job whose progress is seen, the page having no thread to give a job.
//!
//! What a platform does is its [`PlatformNotifications`] (thread-safe: a job's thread updates its notification).
//! Linux: `org.freedesktop.Notifications` (the desktop's server: actions, `value` for progress where the server draws
//! it, the text says it elsewhere), the portal's `org.freedesktop.portal.Notification` inside Flatpak. Windows:
//! toasts with the app's AppUserModelID (buttons, a progress bar updated by its data). Android: the framework's
//! `NotificationManager` (channels, actions back to the app, progress, `POST_NOTIFICATIONS` asked on Android 13+), the
//! foreground service `dev.kompozr.notifications.KompozNotifications$JobService`. macOS: UNUserNotificationCenter
//! (actions through categories, an update replacing a notification by its identifier). The web: the Notification API
//! where the user allowed it (no buttons, no progress bar). Headless: written down, not shown (a
//! [`RecordingNotifications`] each time a headless platform starts; a test gives its own through
//! [`set_notifications_backend`]). See docs/limits.md.
//!
//! (stage 20) A KompozR library: the platform's backend is installed as the platform starts (its UI thread's), the
//! `POST_NOTIFICATIONS` permission's provider set where the platform asks for it itself (a desktop's, the web's:
//! `kompoz_ui::permissions::PermissionProvider`); on Android its Gradle module `:kompoz-notifications` brings
//! `KompozNotifications`, the job's foreground service, the buttons' receiver and the permissions
//! (`POST_NOTIFICATIONS`, `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_DATA_SYNC`). The data a notification carries
//! ([`Notification`], [`NotificationAction`], [`NotificationProgress`], [`DEFAULT_CHANNEL_ID`]) is kompoz-ui's, shared
//! with the tray's notifications.

#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]
// (Compose's names: `LocalNotificationManager`, `NotificationChannel(…)`)
#![allow(non_upper_case_globals, non_snake_case)]

#[cfg(any(target_os = "android", test))]
mod android;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
mod macos;
/// (stage 20 WP4c) macOS's Notification Center (moved here from the core platform): the app's notifications and a
/// tray icon's (kompoz-tray's: [`notify_tray`](macos_center::notify_tray),
/// [`set_tray_click_handler`](macos_center::set_tray_click_handler)) through its one delegate.
#[cfg(target_os = "macos")]
pub mod macos_center;
// (the AppleScript of a bare program's notification: tested on every host)
#[cfg(any(target_os = "macos", test))]
mod macos_script;
#[cfg(target_family = "wasm")]
mod web;
#[cfg(windows)]
mod windows;
// (a toast's XML and its arguments: Windows' backend's, tested on every host)
#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
mod toast_xml;

// (Kotlin's toString() of its enums: `cargo xtask kotlin-index`'s)
mod kotlin_names;
// (a notification's pictures as the platforms take them: pixels, PNG, a data URL)
mod icon;
// (what a notification carries: the app's own and a tray icon's)
mod data;
pub use data::{
    DEFAULT_CHANNEL_ID, Notification, NotificationAction, NotificationProgress, NotificationType, remember_notification,
};

use kompoz_coroutines::CoroutineContext;
use kompoz_runtime::{KompozitionLocal, KotlinProperties, SideEffect, kompozable, named, remember};
use kompoz_ui::permissions::{ManifestPermission, PermissionProvider, PermissionStatus, set_permission_provider};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

/// The action id of a job's Cancel button (a [`NotificationActionEvent`] with it cancels the job, and isn't handed to
/// the app).
pub const FOREGROUND_JOB_CANCEL_ACTION: &str = "dev.kompozr.cancel";

/// How often a job's notification is updated at most, in nanoseconds (Android drops a quicker app's updates; the
/// desktops' servers redraw each).
const JOB_UPDATE_INTERVAL: i64 = 250_000_000;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// How much a channel's notifications interrupt (Android's `NotificationManager.IMPORTANCE_*`).
///
/// Kotlin: `NotificationImportance`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum NotificationImportance {
    /// In the shade alone, folded (`IMPORTANCE_MIN`).
    Min,
    /// Shown everywhere, without a sound (`IMPORTANCE_LOW`): progress, what runs.
    Low,
    /// With the system's sound (`IMPORTANCE_DEFAULT`).
    #[default]
    Default,
    /// With a sound, over what is on screen (`IMPORTANCE_HIGH`): what the user waits for.
    High,
}

/// A channel of the app's notifications (Android's `NotificationChannelCompat`): what the user can turn off or quieten
/// in the system's settings, by its name. Android alone has them; elsewhere a channel's importance is its
/// notifications' urgency.
#[derive(Clone, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct NotificationChannel {
    pub id: String,
    /// What the system's settings call it.
    pub name: String,
    pub importance: NotificationImportance,
    /// What the system's settings say of it (empty: nothing).
    pub description: String,
}

/// `NotificationChannel(id, name, importance = NotificationImportance.Default, description = "")`.
#[named(type)]
pub fn NotificationChannel(
    id: impl Into<String>,
    name: impl Into<String>,
    #[default(NotificationImportance::Default)] importance: NotificationImportance,
    #[default(String::new())] description: String,
) -> NotificationChannel {
    NotificationChannel { id: id.into(), name: name.into(), importance, description }
}

/// What the user did with a notification of the app's: pressed its button `action_id`, or clicked the notification
/// itself (`action_id` empty).
#[derive(Clone, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct NotificationActionEvent {
    /// The id it was shown under ([`NotificationManager::notify`]'s).
    pub notification_id: i32,
    /// The button's [`NotificationAction::id`]; empty: the notification itself.
    pub action_id: String,
}

impl NotificationActionEvent {
    /// Whether the notification itself was clicked (not one of its buttons).
    pub fn is_default(&self) -> bool {
        self.action_id.is_empty()
    }
}

/// Which kind of foreground service a long job is on Android (`ServiceInfo.FOREGROUND_SERVICE_TYPE_*`, what the
/// system lets each run for): elsewhere the same.
///
/// Kotlin: `ForegroundServiceType`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ForegroundServiceType {
    /// Data moved or processed: files copied, uploaded, backed up (`dataSync`; on Android 15 up to 6 hours a day,
    /// then the job is cancelled).
    #[default]
    DataSync,
    /// Something short that must not be cut off (`shortService`, Android 14: about 3 minutes, then the job is
    /// cancelled; before Android 14, `dataSync`).
    ShortService,
}

/// Where a long job is.
///
/// Kotlin: `ForegroundJobState`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ForegroundJobState {
    #[default]
    Running,
    /// Its work returned.
    Completed,
    /// It was cancelled (its Cancel button, [`ForegroundJob::cancel`], the system's time limit) and its work returned.
    Cancelled,
    /// Its work panicked.
    Failed,
}

impl ForegroundJobState {
    fn from_u8(v: u8) -> ForegroundJobState {
        match v {
            1 => ForegroundJobState::Completed,
            2 => ForegroundJobState::Cancelled,
            3 => ForegroundJobState::Failed,
            _ => ForegroundJobState::Running,
        }
    }
}

/// Where a platform's answer to the notification permission goes: given once, from any thread; dropped without one,
/// "not allowed" is given.
pub struct NotificationPermissionAnswer(Option<Box<dyn FnOnce(bool) + Send>>);

impl NotificationPermissionAnswer {
    pub fn new(send: impl FnOnce(bool) + Send + 'static) -> NotificationPermissionAnswer {
        NotificationPermissionAnswer(Some(Box::new(send)))
    }

    /// Whether the user lets the app notify.
    pub fn give(mut self, allowed: bool) {
        if let Some(send) = self.0.take() {
            send(allowed);
        }
    }
}

impl Drop for NotificationPermissionAnswer {
    fn drop(&mut self) {
        if let Some(send) = self.0.take() {
            send(false);
        }
    }
}

/// A platform's notifications: one for the process, called from any thread (a job's updates come from its own).
pub trait PlatformNotifications: Send + Sync {
    /// `notification` shown under `id`, in place of the one shown under it (updated where it is still there:
    /// without a new sound or banner).
    fn notify(&self, id: i32, notification: &Notification);
    /// The one shown under `id` taken away.
    fn cancel(&self, id: i32);
    /// A channel made (Android's; done again, its name and description change).
    fn create_channel(&self, channel: &NotificationChannel) {
        let _ = channel;
    }
    /// Whether the user lets the app notify (on Android 13+, its `POST_NOTIFICATIONS` granted; macOS, the web: their
    /// authorization).
    fn are_notifications_enabled(&self) -> bool {
        true
    }
    /// The user asked to let the app notify where the system asks (Android 13+, macOS, the web), the answer given
    /// (at once where it isn't asked).
    fn request_permission(&self, answer: NotificationPermissionAnswer) {
        answer.give(self.are_notifications_enabled());
    }
    /// A long job starts, shown by `notification` under `id` (Android: its foreground service).
    fn start_foreground(&self, id: i32, notification: &Notification, service_type: ForegroundServiceType) {
        let _ = service_type;
        self.notify(id, notification);
    }
    /// The long job shown under `id` ended: its notification taken away (Android: the service stopped with the last).
    fn stop_foreground(&self, id: i32) {
        self.cancel(id);
    }
}

// ---- Actions, from any thread to the handlers composed ----

/// What the platforms told and no handler took yet, the handlers composed (the last is told), and who waits.
#[derive(Default)]
struct Actions {
    queue: std::collections::VecDeque<NotificationActionEvent>,
    /// The handlers by when they were composed (the last takes what comes).
    handlers: Vec<u64>,
    wakers: Vec<(u64, Waker)>,
}

static ACTIONS: Mutex<Actions> =
    Mutex::new(Actions { queue: std::collections::VecDeque::new(), handlers: Vec::new(), wakers: Vec::new() });
static NEXT_HANDLER: AtomicU64 = AtomicU64::new(1);

/// What handles a notification's button while no [`NotificationActionHandler`] is composed.
pub type BackgroundNotificationActionHandler = Arc<dyn Fn(NotificationActionEvent) + Send + Sync>;

static BACKGROUND: Mutex<Option<BackgroundNotificationActionHandler>> = Mutex::new(None);

/// (stage 19) What handles a notification's button pressed while no [`NotificationActionHandler`] is composed (none:
/// it waits for one): on Android, a button pressed with the app's UI closed — its process started for it, the
/// handler set by the app's process hook (`android_app!`'s `process = …`) — runs it on the main thread without
/// opening the app (a "Mark as read", a "Snooze"). The notification itself clicked isn't given to it: that opens the
/// app, whose handler is told. Elsewhere, called on the thread the platform tells the action on.
pub fn set_background_notification_action_handler(handler: Option<BackgroundNotificationActionHandler>) {
    *lock(&BACKGROUND) = handler;
}

/// The user did something with a notification of the app's (a platform's, from any thread): a running job's Cancel
/// cancels it; the rest goes to the [`NotificationActionHandler`] composed last (or waits for one; a button pressed
/// while none is composed goes to the background handler where there is one).
pub fn deliver_notification_action(event: NotificationActionEvent) {
    if event.action_id == FOREGROUND_JOB_CANCEL_ACTION {
        if let Some(job) = running_job(event.notification_id) {
            job.cancel();
        }
        return;
    }
    if !event.is_default() && lock(&ACTIONS).handlers.is_empty() {
        let background = lock(&BACKGROUND).clone();
        if let Some(handler) = background {
            handler(event);
            return;
        }
    }
    let wakers: Vec<Waker> = {
        let mut a = lock(&ACTIONS);
        a.queue.push_back(event);
        a.wakers.drain(..).map(|(_, w)| w).collect()
    };
    for w in wakers {
        w.wake();
    }
}

/// A handler's place among the handlers composed, until dropped.
struct HandlerSlot(u64);

impl HandlerSlot {
    fn new() -> HandlerSlot {
        let id = NEXT_HANDLER.fetch_add(1, Ordering::Relaxed);
        let wakers: Vec<Waker> = {
            let mut a = lock(&ACTIONS);
            a.handlers.push(id);
            a.wakers.drain(..).map(|(_, w)| w).collect()
        };
        // (the one below it no longer takes what comes)
        wakers.into_iter().for_each(Waker::wake);
        HandlerSlot(id)
    }
}

impl Drop for HandlerSlot {
    fn drop(&mut self) {
        let wakers: Vec<Waker> = {
            let mut a = lock(&ACTIONS);
            a.handlers.retain(|h| *h != self.0);
            a.wakers.drain(..).map(|(_, w)| w).collect()
        };
        // (the one below it takes what comes now)
        wakers.into_iter().for_each(Waker::wake);
    }
}

/// The next event for handler `slot`, when it is the last composed.
struct NextAction<'a>(&'a HandlerSlot);

impl Future for NextAction<'_> {
    type Output = NotificationActionEvent;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<NotificationActionEvent> {
        let mut a = lock(&ACTIONS);
        if a.handlers.last() == Some(&self.0.0)
            && let Some(e) = a.queue.pop_front()
        {
            return Poll::Ready(e);
        }
        let id = self.0.0;
        a.wakers.retain(|(h, _)| *h != id);
        a.wakers.push((id, cx.waker().clone()));
        Poll::Pending
    }
}

/// What the user does with the app's notifications, while this is composed: `on_action` given each
/// [`NotificationActionEvent`] (a button pressed, the notification clicked) on the UI thread. Where several are
/// composed, the one composed last is told (as `BackHandler`s are); what comes while none is waits for one (on Android
/// a notification's button pressed after the app was closed: as it opens again). A long job's Cancel isn't told: it
/// cancels the job.
#[kompozable]
pub fn NotificationActionHandler(
    #[default(true)] enabled: bool,
    on_action: impl Fn(NotificationActionEvent) + 'static,
) {
    let current: Rc<RefCell<Rc<dyn Fn(NotificationActionEvent)>>> = remember(|| {
        let none: Rc<dyn Fn(NotificationActionEvent)> = Rc::new(|_| {});
        Rc::new(RefCell::new(none))
    });
    let c = current.clone();
    let f: Rc<dyn Fn(NotificationActionEvent)> = Rc::new(on_action);
    SideEffect(move || *c.borrow_mut() = f.clone());
    let c = current.clone();
    kompoz_coroutines::LaunchedEffect(enabled, async move {
        if !enabled {
            return;
        }
        let slot = HandlerSlot::new();
        loop {
            let event = NextAction(&slot).await;
            let f = c.borrow().clone();
            f(event);
        }
    });
}

// ---- The manager ----

/// The ids the app shows notifications under (what `cancel_all` takes away), the jobs among them.
static SHOWN: Mutex<BTreeSet<i32>> = Mutex::new(BTreeSet::new());
static JOBS: Mutex<Vec<(i32, Weak<JobShared>)>> = Mutex::new(Vec::new());

fn running_job(id: i32) -> Option<ForegroundJob> {
    lock(&JOBS)
        .iter()
        .filter(|(i, _)| *i == id)
        .find_map(|(_, j)| j.upgrade())
        .filter(|j| j.state.load(Ordering::Acquire) == 0)
        .map(ForegroundJob)
}

// ---- The platform's notifications (the library's installer, a test's) ----

kompoz_runtime::tls::thread_local! {
    /// The platform's notifications (its installer's: on the UI thread), made as they are first asked for.
    static SYSTEM: Cell<Option<fn() -> Option<Arc<dyn PlatformNotifications>>>> = const { Cell::new(None) };
    /// A test's, in place of the platform's.
    static BACKEND: RefCell<Option<Arc<dyn PlatformNotifications>>> = const { RefCell::new(None) };
    /// The headless platform's: written down, not shown (a new one each time a headless platform starts).
    static HEADLESS: RefCell<Option<Arc<RecordingNotifications>>> = const { RefCell::new(None) };
}

/// The headless platform's notifications (this thread's latest).
fn headless_notifications() -> Option<Arc<dyn PlatformNotifications>> {
    HEADLESS.with(|h| h.borrow().clone()).map(|n| n as Arc<dyn PlatformNotifications>)
}

/// The library's installer: the platform's notifications as a platform starts (on its UI thread), and the
/// `POST_NOTIFICATIONS` permission's provider where the platform asks for it itself. Headless: notifications written
/// down (an app's tests, scripts and pictures see it as on a device: its notifications on, allowed).
fn start(start: &kompoz_platform_sys::library::Start) {
    use kompoz_platform_sys::library::PlatformKind;
    let system: Option<fn() -> Option<Arc<dyn PlatformNotifications>>> = match start.platform {
        PlatformKind::Headless => {
            HEADLESS.with(|h| *h.borrow_mut() = Some(Arc::new(RecordingNotifications::new())));
            Some(headless_notifications)
        }
        #[cfg(target_os = "linux")]
        PlatformKind::Wayland | PlatformKind::X11 => Some(linux::notifications),
        #[cfg(windows)]
        PlatformKind::Windows => Some(windows::notifications),
        #[cfg(target_os = "macos")]
        PlatformKind::MacOs => {
            macos_center::prepare();
            Some(macos::notifications)
        }
        #[cfg(target_os = "android")]
        PlatformKind::Android => Some(android::notifications),
        #[cfg(target_family = "wasm")]
        PlatformKind::Web => Some(web::notifications),
        _ => None,
    };
    SYSTEM.with(|s| s.set(system));
    if start.platform != PlatformKind::Android {
        set_permission_provider(ManifestPermission::POST_NOTIFICATIONS, Some(Rc::new(NotificationPermissionProvider)));
    }
}

#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-notifications").on_jni_load(jni_load).on_start(start)
);
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-notifications").on_start(start));

/// The notifications in place of the platform's on this thread (a test's; none: the platform's again); the
/// `POST_NOTIFICATIONS` permission's provider set too (a desktop's run-time permissions ask them).
pub fn set_notifications_backend(backend: Option<Arc<dyn PlatformNotifications>>) {
    BACKEND.with(|b| *b.borrow_mut() = backend);
    set_permission_provider(ManifestPermission::POST_NOTIFICATIONS, Some(Rc::new(NotificationPermissionProvider)));
}

/// The notifications of this thread: a test's, else the platform's.
pub fn notifications_backend() -> Option<Arc<dyn PlatformNotifications>> {
    BACKEND.with(|b| b.borrow().clone()).or_else(|| SYSTEM.with(Cell::get).and_then(|system| system()))
}

/// The `POST_NOTIFICATIONS` permission where the platform asks for it itself (a desktop's, the web's): whether the
/// user lets the app notify, asked as the notifications ask.
struct NotificationPermissionProvider;

impl PermissionProvider for NotificationPermissionProvider {
    fn status(&self) -> PermissionStatus {
        match notifications_backend() {
            Some(n) if n.are_notifications_enabled() => PermissionStatus::Granted,
            Some(_) => PermissionStatus::NotDetermined,
            None => PermissionStatus::Unavailable,
        }
    }
    fn request(&self, done: Box<dyn FnOnce(PermissionStatus) + Send>) {
        match notifications_backend() {
            Some(n) => n.request_permission(NotificationPermissionAnswer::new(move |allowed| {
                done(if allowed { PermissionStatus::Granted } else { PermissionStatus::Denied })
            })),
            None => done(PermissionStatus::Unavailable),
        }
    }
}

/// The app's notifications ([`LocalNotificationManager`]'s; Android's `NotificationManagerCompat`). From the UI
/// thread; where the platform has none (headless, outside a host), what it is asked does nothing.
#[derive(Clone, Default)]
pub struct NotificationManager(Option<Arc<dyn PlatformNotifications>>);

impl PartialEq for NotificationManager {
    fn eq(&self, other: &NotificationManager) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        }
    }
}

impl fmt::Debug for NotificationManager {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("NotificationManager").field("available", &self.is_available()).finish()
    }
}

impl NotificationManager {
    /// The notifications of `backend` (a test's), not the thread's.
    pub fn with_backend(backend: Arc<dyn PlatformNotifications>) -> NotificationManager {
        NotificationManager(Some(backend))
    }

    fn backend(&self) -> Option<Arc<dyn PlatformNotifications>> {
        self.0.clone().or_else(notifications_backend)
    }

    /// Whether the platform has notifications for the app.
    pub fn is_available(&self) -> bool {
        self.backend().is_some()
    }

    /// `notification` shown under `id` (the app's own number): a notification already shown under it is updated in
    /// place, without a new sound or banner (a progress moved, a text changed).
    pub fn notify(&self, id: i32, notification: Notification) {
        if let Some(b) = self.backend() {
            lock(&SHOWN).insert(id);
            b.notify(id, &notification);
        }
    }

    /// The notification shown under `id` taken away (a job's: the job goes on, without its notification until it
    /// updates it).
    pub fn cancel(&self, id: i32) {
        if let Some(b) = self.backend() {
            lock(&SHOWN).remove(&id);
            b.cancel(id);
        }
    }

    /// Every notification the app showed taken away, but its running jobs'.
    pub fn cancel_all(&self) {
        let Some(b) = self.backend() else { return };
        let ids: Vec<i32> = std::mem::take(&mut *lock(&SHOWN)).into_iter().collect();
        for id in ids {
            if running_job(id).is_some() {
                lock(&SHOWN).insert(id);
            } else {
                b.cancel(id);
            }
        }
    }

    /// A channel of the app's made (Android's; elsewhere its importance is kept for the notifications naming it).
    pub fn create_notification_channel(&self, channel: NotificationChannel) {
        if let Some(b) = self.backend() {
            b.create_channel(&channel);
        }
    }

    /// Whether the user lets the app notify (Android 13+: `POST_NOTIFICATIONS` granted and the app's notifications
    /// on; macOS, the web: allowed).
    pub fn are_notifications_enabled(&self) -> bool {
        self.backend().is_some_and(|b| b.are_notifications_enabled())
    }

    /// Asks the user to let the app notify, where the system asks (Android 13+: `POST_NOTIFICATIONS`, its own
    /// dialog; macOS: the Notification Center's; the web: the browser's), and waits for the answer: whether they do.
    /// Where it isn't asked, at once: whether the app may.
    pub async fn request_permission(&self) -> bool {
        let Some(b) = self.backend() else { return false };
        let shared: Arc<Mutex<(Option<bool>, Option<Waker>)>> = Arc::new(Mutex::new((None, None)));
        let s = shared.clone();
        b.request_permission(NotificationPermissionAnswer::new(move |allowed| {
            let waker = {
                let mut s = lock(&s);
                s.0 = Some(allowed);
                s.1.take()
            };
            if let Some(w) = waker {
                w.wake();
            }
        }));
        std::future::poll_fn(move |cx| {
            let mut s = lock(&shared);
            match s.0 {
                Some(a) => Poll::Ready(a),
                None => {
                    s.1 = Some(cx.waker().clone());
                    Poll::Pending
                }
            }
        })
        .await
    }
}

#[named]
impl NotificationManager {
    /// Runs `work` as a long job: on a thread of its own (on the web, the page's: its work runs to its end in one turn
    /// of the page's, its `sleep` not waiting — a job whose progress is to be seen there is
    /// [`launch_foreground_job`](Self::launch_foreground_job)'s), shown under `id` by `notification`
    /// made ongoing, with a Cancel button (`cancel_title`; empty: Android's own word, elsewhere "Cancel") that cancels
    /// it; its progress and text follow what `work` sets ([`ForegroundJobScope`]), its notification taken away as it
    /// ends. On Android the app's foreground service runs it (`service_type`), so that it goes on while the app is
    /// away (the app's manifest declares the service's permissions: see the guide). Cancelling only asks: `work` looks
    /// at [`is_cancelled`](ForegroundJobScope::is_cancelled) and returns.
    pub fn start_foreground_job(
        &self,
        id: i32,
        notification: Notification,
        #[default(String::new())] cancel_title: String,
        #[default(ForegroundServiceType::DataSync)] service_type: ForegroundServiceType,
        work: impl FnOnce(&ForegroundJobScope) + Send + 'static,
    ) -> ForegroundJob {
        let shared = self.begin_job(id, notification, cancel_title, service_type);
        let s = shared.clone();
        let run = move || {
            let scope = ForegroundJobScope { shared: s.clone() };
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&scope)));
            s.end(match outcome {
                Ok(()) if s.cancelled.load(Ordering::Acquire) => ForegroundJobState::Cancelled,
                Ok(()) => ForegroundJobState::Completed,
                Err(_) => ForegroundJobState::Failed,
            });
        };
        #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
        if std::thread::Builder::new().name(format!("kompoz-job-{id}")).spawn(run).is_err() {
            shared.end(ForegroundJobState::Failed);
        }
        #[cfg(all(target_family = "wasm", target_os = "unknown"))]
        kompoz_coroutines::run_in_background(run);
        ForegroundJob(shared)
    }

    /// (stage 19) Runs `work` as a long job, as [`start_foreground_job`](Self::start_foreground_job) does (its
    /// ongoing notification with a Cancel button, on Android the foreground service), but as a coroutine of the UI
    /// thread's: its waits are suspensions (`delay`), the UI going on meanwhile, so that its progress lands over time
    /// on every platform — on the web too, where a job's thread is the page's and a blocking
    /// [`sleep`](ForegroundJobScope::sleep) can't wait. Heavy work in it goes to the background (`withBackground`),
    /// as any coroutine's; `sleep` would hold the UI thread. Cancelled (its Cancel button,
    /// [`ForegroundJob::cancel`]), it stops at its next suspension, as a cancelled coroutine does (what it owns
    /// dropped; [`is_cancelled`](ForegroundJobScope::is_cancelled) says so in between), and ends `Cancelled`.
    ///
    /// Kotlin: `launchForegroundJob(id, notification, cancelTitle = "", serviceType = ForegroundServiceType.DataSync, work: suspend ForegroundJobScope.() -> Unit): ForegroundJob`
    pub fn launch_foreground_job<Fut: Future<Output = ()> + 'static>(
        &self,
        id: i32,
        notification: Notification,
        #[default(String::new())] cancel_title: String,
        #[default(ForegroundServiceType::DataSync)] service_type: ForegroundServiceType,
        work: impl FnOnce(ForegroundJobScope) -> Fut + 'static,
    ) -> ForegroundJob {
        let shared = self.begin_job(id, notification, cancel_title, service_type);
        let Some(dispatcher) = kompoz_coroutines::Dispatcher::try_main() else {
            // (no UI thread's dispatcher to run it on: a thread without a host)
            shared.end(ForegroundJobState::Failed);
            return ForegroundJob(shared);
        };
        let ending = JobEnding(Some(shared.clone()));
        let future = work(ForegroundJobScope { shared: shared.clone() });
        let scope = kompoz_coroutines::CoroutineScope::new_supervisor(&dispatcher, CoroutineContext::new());
        scope.launch(async move {
            let job = ending.0.clone().expect("the job");
            let mut future = std::pin::pin!(kompoz_coroutines::run_catching(future));
            // (polled until it ends, or until it is cancelled: then dropped where it waits)
            let outcome = std::future::poll_fn(|cx| {
                *lock(&job.cancel_waker) = Some(cx.waker().clone());
                if job.cancelled.load(Ordering::Acquire) {
                    return Poll::Ready(None);
                }
                future.as_mut().poll(cx).map(Some)
            })
            .await;
            ending.finish(match outcome {
                Some(Ok(())) if job.cancelled.load(Ordering::Acquire) => ForegroundJobState::Cancelled,
                Some(Ok(())) => ForegroundJobState::Completed,
                Some(Err(failure)) => {
                    eprintln!("kompoz: the long job {} failed: {}", job.id, failure.message());
                    ForegroundJobState::Failed
                }
                None => ForegroundJobState::Cancelled,
            });
        });
        ForegroundJob(shared)
    }
}

impl NotificationManager {
    /// A long job's beginning: the one running under `id` cancelled, its notification made ongoing with a Cancel
    /// button and shown (Android: the foreground service started).
    fn begin_job(
        &self,
        id: i32,
        notification: Notification,
        cancel_title: String,
        service_type: ForegroundServiceType,
    ) -> Arc<JobShared> {
        if let Some(old) = running_job(id) {
            old.cancel();
        }
        let mut notification = notification;
        notification.ongoing = true;
        notification.actions.retain(|a| a.id != FOREGROUND_JOB_CANCEL_ACTION);
        notification.actions.push(NotificationAction { id: FOREGROUND_JOB_CANCEL_ACTION.into(), title: cancel_title });
        let backend = self.backend();
        let shared = Arc::new(JobShared {
            id,
            backend: backend.clone(),
            cancelled: AtomicBool::new(false),
            state: AtomicU8::new(0),
            shown: Mutex::new(Shown { notification: notification.clone(), posted_at: i64::MIN, dirty: false }),
            wake: Condvar::new(),
            cancel_waker: Mutex::new(None),
            waiters: Mutex::new(Vec::new()),
        });
        {
            let mut jobs = lock(&JOBS);
            jobs.retain(|(_, j)| j.strong_count() > 0);
            jobs.push((id, Arc::downgrade(&shared)));
        }
        if let Some(b) = &backend {
            lock(&SHOWN).insert(id);
            b.start_foreground(id, &notification, service_type);
        }
        shared
    }
}

/// A launched job's end, told once: as its coroutine ends, or as it is dropped unfinished (its scope cancelled, its
/// dispatcher gone): then `Cancelled`.
struct JobEnding(Option<Arc<JobShared>>);

impl JobEnding {
    fn finish(mut self, state: ForegroundJobState) {
        if let Some(job) = self.0.take() {
            job.end(state);
        }
    }
}

impl Drop for JobEnding {
    fn drop(&mut self) {
        if let Some(job) = self.0.take() {
            job.end(ForegroundJobState::Cancelled);
        }
    }
}

/// The app's notifications: the platform's (the library's backend), or a test's.
pub static LocalNotificationManager: KompozitionLocal<NotificationManager> =
    KompozitionLocal::new_static(NotificationManager::default);

// ---- Long jobs ----

/// A job's notification as it is now, and when it was last shown.
struct Shown {
    notification: Notification,
    /// Monotonic nanoseconds.
    posted_at: i64,
    /// Changed since it was shown.
    dirty: bool,
}

struct JobShared {
    id: i32,
    backend: Option<Arc<dyn PlatformNotifications>>,
    cancelled: AtomicBool,
    /// [`ForegroundJobState`]'s number (0: running).
    state: AtomicU8,
    shown: Mutex<Shown>,
    /// What a sleeping job waits on (cancelling wakes it).
    wake: Condvar,
    /// A launched job's coroutine, woken as it is cancelled (to stop where it waits).
    cancel_waker: Mutex<Option<Waker>>,
    /// Who waits for it to end.
    waiters: Mutex<Vec<Waker>>,
}

impl JobShared {
    fn cancel(&self) {
        if !self.cancelled.swap(true, Ordering::AcqRel) {
            {
                let _guard = lock(&self.shown);
                self.wake.notify_all();
            }
            let waker = lock(&self.cancel_waker).take();
            if let Some(w) = waker {
                w.wake();
            }
        }
    }

    /// Its notification changed: shown now, unless it was shown less than [`JOB_UPDATE_INTERVAL`] ago (then as it
    /// next changes after that).
    fn changed(&self, change: impl FnOnce(&mut Notification)) {
        let mut shown = lock(&self.shown);
        change(&mut shown.notification);
        shown.dirty = true;
        let now = kompoz_runtime::clock::monotonic_nanos();
        if self.state.load(Ordering::Acquire) != 0 || now.saturating_sub(shown.posted_at) < JOB_UPDATE_INTERVAL {
            return;
        }
        shown.posted_at = now;
        shown.dirty = false;
        let n = shown.notification.clone();
        drop(shown);
        if let Some(b) = &self.backend {
            b.notify(self.id, &n);
        }
    }

    /// Ended as `state`: what changed since it was last shown shown first (the last progress and text always land:
    /// where the platform keeps the ended job's notification a moment, the web's, it is what it says), then its
    /// notification taken away.
    fn end(&self, state: ForegroundJobState) {
        let last = {
            let mut shown = lock(&self.shown);
            self.state.store(state as u8, Ordering::Release);
            std::mem::take(&mut shown.dirty).then(|| shown.notification.clone())
        };
        if let Some(b) = &self.backend {
            if let Some(n) = last {
                b.notify(self.id, &n);
            }
            lock(&SHOWN).remove(&self.id);
            b.stop_foreground(self.id);
        }
        lock(&JOBS).retain(|(i, j)| !(*i == self.id && std::ptr::eq(j.as_ptr(), self)));
        let waiters = std::mem::take(&mut *lock(&self.waiters));
        waiters.into_iter().for_each(Waker::wake);
    }
}

/// A long job ([`NotificationManager::start_foreground_job`]'s): to cancel it, see where it is, wait for its end.
#[derive(Clone)]
pub struct ForegroundJob(Arc<JobShared>);

impl PartialEq for ForegroundJob {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for ForegroundJob {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("ForegroundJob").field("id", &self.0.id).field("state", &self.state()).finish()
    }
}

impl ForegroundJob {
    /// The id its notification is shown under.
    pub fn id(&self) -> i32 {
        self.0.id
    }

    /// Asks it to stop (its work sees [`is_cancelled`](ForegroundJobScope::is_cancelled), a sleep of its ends).
    pub fn cancel(&self) {
        self.0.cancel();
    }

    pub fn state(&self) -> ForegroundJobState {
        ForegroundJobState::from_u8(self.0.state.load(Ordering::Acquire))
    }

    /// Whether its work still runs.
    pub fn is_active(&self) -> bool {
        self.state() == ForegroundJobState::Running
    }

    /// Whether it was asked to stop.
    pub fn is_cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::Acquire)
    }

    /// Waits for its work to end: how it ended.
    pub async fn join(&self) -> ForegroundJobState {
        let shared = self.0.clone();
        std::future::poll_fn(move |cx| {
            let mut waiters = lock(&shared.waiters);
            let state = ForegroundJobState::from_u8(shared.state.load(Ordering::Acquire));
            if state != ForegroundJobState::Running {
                return Poll::Ready(state);
            }
            waiters.push(cx.waker().clone());
            Poll::Pending
        })
        .await
    }
}

/// What a long job's work has of it, on its thread: its notification's progress and text, whether it was cancelled.
pub struct ForegroundJobScope {
    shared: Arc<JobShared>,
}

impl fmt::Debug for ForegroundJobScope {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("ForegroundJobScope").field("id", &self.shared.id).finish()
    }
}

impl ForegroundJobScope {
    /// The id its notification is shown under.
    pub fn id(&self) -> i32 {
        self.shared.id
    }

    /// Whether the job was asked to stop: the work returns as soon as it can.
    pub fn is_cancelled(&self) -> bool {
        self.shared.cancelled.load(Ordering::Acquire)
    }

    /// Its progress bar at `progress` of `max` (updated at most four times a second).
    pub fn set_progress(&self, progress: i32, max: i32) {
        self.shared.changed(|n| n.progress = Some(NotificationProgress { progress, max, indeterminate: false }));
    }

    /// Its progress bar running without an end known.
    pub fn set_indeterminate(&self) {
        self.shared.changed(|n| n.progress = Some(NotificationProgress { progress: 0, max: 0, indeterminate: true }));
    }

    /// Its notification's text.
    pub fn set_message(&self, message: impl Into<String>) {
        let message = message.into();
        self.shared.changed(|n| n.message = message);
    }

    /// Its notification's title.
    pub fn set_title(&self, title: impl Into<String>) {
        let title = title.into();
        self.shared.changed(|n| n.title = title);
    }

    /// Waits `millis` milliseconds, or until the job is cancelled: whether it wasn't (on the web, where the page's
    /// thread can't wait: at once). A launched job's work ([`NotificationManager::launch_foreground_job`]) suspends with
    /// `delay` instead: this would hold the UI thread.
    pub fn sleep(&self, millis: i64) -> bool {
        #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
        {
            let until =
                kompoz_runtime::clock::monotonic_nanos().saturating_add(millis.max(0).saturating_mul(1_000_000));
            let mut guard = lock(&self.shared.shown);
            while !self.is_cancelled() {
                let left = until - kompoz_runtime::clock::monotonic_nanos();
                if left <= 0 {
                    break;
                }
                guard = match self.shared.wake.wait_timeout(guard, Duration::from_nanos(left as u64)) {
                    Ok((g, _)) => g,
                    Err(e) => e.into_inner().0,
                };
            }
        }
        #[cfg(all(target_family = "wasm", target_os = "unknown"))]
        let _ = (millis, Duration::ZERO);
        !self.is_cancelled()
    }

    /// Its notification shown now as it is (what changed less than a quarter of a second ago included).
    pub fn flush(&self) {
        let n = {
            let mut shown = lock(&self.shared.shown);
            if !shown.dirty {
                return;
            }
            shown.dirty = false;
            shown.posted_at = kompoz_runtime::clock::monotonic_nanos();
            shown.notification.clone()
        };
        if let Some(b) = &self.shared.backend {
            b.notify(self.shared.id, &n);
        }
    }
}

/// Cancels every running job (Android: the system stopped the foreground service, its time limit reached).
pub fn cancel_all_foreground_jobs() {
    let jobs: Vec<Arc<JobShared>> = lock(&JOBS).iter().filter_map(|(_, j)| j.upgrade()).collect();
    for j in jobs {
        j.cancel();
    }
}

/// Notifications that are written down, not shown: the headless platform's, and a test's.
#[derive(Default)]
pub struct RecordingNotifications {
    shown: Mutex<std::collections::BTreeMap<i32, Notification>>,
    /// (stage 20) The app's icon each was shown with, by id.
    icons: Mutex<std::collections::BTreeMap<i32, Option<kompoz_platform_sys::system::AppIcon>>>,
    channels: Mutex<Vec<NotificationChannel>>,
    log: Mutex<Vec<String>>,
    /// The user doesn't let the app notify (until asked: then they do, unless `refuses`).
    denied: AtomicBool,
    refuses: AtomicBool,
}

impl fmt::Debug for RecordingNotifications {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("RecordingNotifications").field("shown", &*lock(&self.shown)).finish()
    }
}

impl RecordingNotifications {
    pub fn new() -> RecordingNotifications {
        RecordingNotifications::default()
    }

    /// What is shown now, by id.
    pub fn shown(&self) -> std::collections::BTreeMap<i32, Notification> {
        lock(&self.shown).clone()
    }

    /// (stage 20) The app's icon each notification shown now went with, by id
    /// (`kompoz_platform_sys::system::app_icon` as it was shown: what a platform shows where the system knows no
    /// icon of its own for the app — Linux's `image-data` of an app run from its build folder, Windows' `IconUri`
    /// of an unpackaged one —; none where the app had none then).
    pub fn app_icons(&self) -> std::collections::BTreeMap<i32, Option<kompoz_platform_sys::system::AppIcon>> {
        lock(&self.icons).clone()
    }

    /// The channels made.
    pub fn channels(&self) -> Vec<NotificationChannel> {
        lock(&self.channels).clone()
    }

    /// What it was asked since, a line each (`notify 3 Title`, `cancel 3`, `start 7 DataSync`, `stop 7`,
    /// `channel id`, `permission`), taken.
    pub fn take_log(&self) -> Vec<String> {
        std::mem::take(&mut *lock(&self.log))
    }

    /// The user doesn't let the app notify until asked (`refuses`: and says no then).
    pub fn set_denied(&self, denied: bool, refuses: bool) {
        self.denied.store(denied, Ordering::Release);
        self.refuses.store(refuses, Ordering::Release);
    }

    fn write(&self, line: String) {
        lock(&self.log).push(line);
    }
}

impl PlatformNotifications for RecordingNotifications {
    fn notify(&self, id: i32, notification: &Notification) {
        self.write(format!("notify {id} {}", notification.title));
        lock(&self.shown).insert(id, notification.clone());
        lock(&self.icons).insert(id, kompoz_platform_sys::system::app_icon());
    }
    fn cancel(&self, id: i32) {
        self.write(format!("cancel {id}"));
        lock(&self.shown).remove(&id);
        lock(&self.icons).remove(&id);
    }
    fn create_channel(&self, channel: &NotificationChannel) {
        self.write(format!("channel {}", channel.id));
        let mut channels = lock(&self.channels);
        channels.retain(|c| c.id != channel.id);
        channels.push(channel.clone());
    }
    fn are_notifications_enabled(&self) -> bool {
        !self.denied.load(Ordering::Acquire)
    }
    fn request_permission(&self, answer: NotificationPermissionAnswer) {
        self.write("permission".into());
        if !self.refuses.load(Ordering::Acquire) {
            self.denied.store(false, Ordering::Release);
        }
        answer.give(self.are_notifications_enabled());
    }
    fn start_foreground(&self, id: i32, notification: &Notification, service_type: ForegroundServiceType) {
        self.write(format!("start {id} {service_type:?}"));
        lock(&self.shown).insert(id, notification.clone());
        lock(&self.icons).insert(id, kompoz_platform_sys::system::app_icon());
    }
    fn stop_foreground(&self, id: i32) {
        self.write(format!("stop {id}"));
        lock(&self.shown).remove(&id);
        lock(&self.icons).remove(&id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_button_pressed_with_no_handler_composed_goes_to_the_background_handler() {
        let told = Arc::new(Mutex::new(Vec::new()));
        let t = told.clone();
        set_background_notification_action_handler(Some(Arc::new(move |e: NotificationActionEvent| {
            lock(&t).push(e.action_id);
        })));
        deliver_notification_action(NotificationActionEvent { notification_id: 7, action_id: "read".into() });
        // (the notification itself clicked opens the app: it waits for the app's handler)
        deliver_notification_action(NotificationActionEvent { notification_id: 7, action_id: String::new() });
        set_background_notification_action_handler(None);
        assert_eq!(*lock(&told), ["read"]);
        let waiting: Vec<NotificationActionEvent> = lock(&ACTIONS).queue.drain(..).collect();
        assert_eq!(waiting, [NotificationActionEvent { notification_id: 7, action_id: String::new() }]);
    }

    /// What a platform was shown, each notification's text with its progress (`notify 4 Dosya 3 / 9\n33%`).
    #[derive(Default)]
    struct Texts(Mutex<Vec<String>>);

    impl PlatformNotifications for Texts {
        fn notify(&self, id: i32, n: &Notification) {
            lock(&self.0).push(format!("notify {id} {}", n.message_with_progress()));
        }
        fn cancel(&self, id: i32) {
            lock(&self.0).push(format!("cancel {id}"));
        }
        fn stop_foreground(&self, id: i32) {
            lock(&self.0).push(format!("stop {id}"));
        }
    }

    #[test]
    fn a_job_s_last_progress_lands_before_it_ends_however_quick_its_updates() {
        let texts = Arc::new(Texts::default());
        let job = JobShared {
            id: 4,
            backend: Some(texts.clone()),
            cancelled: AtomicBool::new(false),
            state: AtomicU8::new(0),
            shown: Mutex::new(Shown {
                notification: Notification::new("İş", "", Default::default()),
                posted_at: i64::MIN,
                dirty: false,
            }),
            wake: Condvar::new(),
            cancel_waker: Mutex::new(None),
            waiters: Mutex::new(Vec::new()),
        };
        // (a job that runs without sleeping, as one does on the web, the page's thread: every update but the first
        // within the interval)
        for i in 1..=9 {
            job.changed(|n| {
                n.message = format!("Dosya {i} / 9");
                n.progress = Some(NotificationProgress { progress: i, max: 9, indeterminate: false });
            });
        }
        job.end(ForegroundJobState::Completed);
        assert_eq!(*lock(&texts.0), ["notify 4 Dosya 1 / 9\n11%", "notify 4 Dosya 9 / 9\n100%", "stop 4"]);

        // Nothing changed since it was shown: nothing shown again.
        let texts = Arc::new(Texts::default());
        let job = JobShared { backend: Some(texts.clone()), state: AtomicU8::new(0), ..job };
        *lock(&job.shown) =
            Shown {
                notification: Notification::new("İş", "", Default::default()), posted_at: i64::MIN, dirty: false
            };
        job.changed(|n| n.message = "Tek".into());
        job.end(ForegroundJobState::Cancelled);
        assert_eq!(*lock(&texts.0), ["notify 4 Tek", "stop 4"]);
    }

    /// (stage 19) A launched job's coroutine dropped before it ended (its scope cancelled, its dispatcher gone):
    /// ended `Cancelled`, its notification taken away; ended once.
    #[test]
    fn a_launched_job_dropped_unfinished_ends_cancelled_once() {
        let texts = Arc::new(Texts::default());
        let job = Arc::new(JobShared {
            id: 5,
            backend: Some(texts.clone()),
            cancelled: AtomicBool::new(false),
            state: AtomicU8::new(0),
            shown: Mutex::new(Shown {
                notification: Notification::new("İş", "", Default::default()),
                posted_at: i64::MIN,
                dirty: false,
            }),
            wake: Condvar::new(),
            cancel_waker: Mutex::new(None),
            waiters: Mutex::new(Vec::new()),
        });
        drop(JobEnding(Some(job.clone())));
        assert_eq!(ForegroundJob(job.clone()).state(), ForegroundJobState::Cancelled);
        assert_eq!(*lock(&texts.0), ["stop 5"]);
        // (finished, it isn't ended again as it drops)
        let texts = Arc::new(Texts::default());
        let job = Arc::into_inner(job).expect("one job");
        let job = Arc::new(JobShared { backend: Some(texts.clone()), state: AtomicU8::new(0), ..job });
        JobEnding(Some(job.clone())).finish(ForegroundJobState::Completed);
        assert_eq!((ForegroundJob(job).state(), lock(&texts.0).len()), (ForegroundJobState::Completed, 1));
    }

    /// (stage 19) Cancelling wakes a launched job's coroutine where it waits.
    #[test]
    fn cancelling_wakes_a_launched_job() {
        struct Flag(AtomicBool);
        impl std::task::Wake for Flag {
            fn wake(self: Arc<Self>) {
                self.0.store(true, Ordering::Release);
            }
        }
        let job = JobShared {
            id: 6,
            backend: None,
            cancelled: AtomicBool::new(false),
            state: AtomicU8::new(0),
            shown: Mutex::new(Shown {
                notification: Notification::new("İş", "", Default::default()),
                posted_at: i64::MIN,
                dirty: false,
            }),
            wake: Condvar::new(),
            cancel_waker: Mutex::new(None),
            waiters: Mutex::new(Vec::new()),
        };
        let flag = Arc::new(Flag(AtomicBool::new(false)));
        *lock(&job.cancel_waker) = Some(Waker::from(flag.clone()));
        job.cancel();
        assert!(flag.0.load(Ordering::Acquire) && job.cancelled.load(Ordering::Acquire));
    }
}
