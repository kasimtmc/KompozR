//! (stage 20 WP4c: a KompozR library of its own, out of the core platform) An icon of the app's in the system tray
//! and the desktop's notifications (Compose Desktop's Tray.desktop.kt and Notification.desktop.kt, 91dff15): [`Tray`] shows its icon while it is composed, its tooltip
//! and menu ([`MenuScope`](kompoz_ui::window::MenuScope)) kept up to date as its caller recomposes, gone as it leaves the composition; a click on
//! the icon is its `on_action`; its menu's items call back as they are clicked.
//!
//! ```text
//! let tray = remember_tray_state();
//! Tray(icon = painter, state = tray.clone(), tooltip = Some("AirLink".into()), on_action = move || shown.set(true),
//!      menu = |menu: &MenuScope| {
//!          menu.Item(text = "Aç".into(), on_click = move || shown.set(true));
//!          menu.Separator();
//!          menu.Item(text = "Çık".into(), on_click = || exit_application());
//!      });
//! Button(on_click = move || tray.send_notification(Notification("AirLink", "3 dosya alındı", NotificationType::Info)), …)
//! ```
//!
//! A notification is shown by the Tray composed with its state: on Linux the desktop's own
//! (`org.freedesktop.Notifications`: KDE's, GNOME's, mako, dunst — there with no tray too); on macOS the
//! Notification Center's (UserNotifications from an app bundle; AppleScript's `display notification` for a program
//! without a bundle); on Windows the tray icon's balloon (AWT's `displayMessage`: a toast on Windows 10 and 11). A
//! click on it is the tray's `on_action`, as AWT's (Linux: the server's default action). One sent before the Tray
//! is composed waits for it (KompozR's; Compose Desktop's is lost). Linux shows the icon as a StatusNotifierItem (KDE;
//! GNOME with the AppIndicator extension), its menu over `com.canonical.dbusmenu`; macOS as an NSStatusItem in the
//! menu bar (a left click its menu, a right click `on_action`, as Compose Desktop's there; `on_action` the left
//! click's too where it has no menu); Windows as an icon of the taskbar's notification area (a right click its
//! menu, a double click `on_action`, as Compose Desktop's there); Android and the web show none
//! ([`is_tray_supported`]).
//!
//! `on_action` may take where the icon was clicked (KompozR's), for a panel opened at it
//! ([`WindowPopup`](kompoz_ui::window::WindowPopup)): screen coordinates as the platform has them (where the StatusNotifierItem
//! host has the icon on Linux, the click's on Windows, the status item's on macOS: below it); none where the host
//! didn't say. One taking nothing is still called.
//!
//! ```text
//! let popup = remember(|| mutable_state_of(None::<WindowPopup>));
//! Tray(icon = painter, on_action = move |at: Option<IntOffset>| popup.set(Some(WindowPopup(anchor = at))));
//! ```
//!
//! In the Kotlin syntax (`onAction = { at -> … }`; `onAction = { … }` still taking
//! nothing): the panel opened where the icon was clicked, closed as the focus goes elsewhere or an Escape goes unused
//! in it; `dismissOnFocusLoss = false` keeps it open as another window takes the focus (a file dragged to it from a
//! file manager), `focusOnHover = true` gives it the keyboard as the pointer comes over it (its shortcuts, Ctrl+V
//! caught by `Modifier.onKeyEvent`, without a click):
//!
//! ```text
//! @Composable
//! fun DropPanel(icon: Painter) {
//!     var popup by remember { mutableStateOf<WindowPopup?>(null) }
//!     Tray(icon = icon, tooltip = "My app", onAction = { at ->
//!         popup = if (popup == null) WindowPopup(anchor = at, dismissOnFocusLoss = false, focusOnHover = true) else null
//!     })
//!     popup?.let { p ->
//!         Window(onCloseRequest = { popup = null }, popup = p, state = rememberWindowState(size = DpSize(380.dp, 560.dp))) {
//!             Text("drop files here")
//!         }
//!     }
//! }
//! ```
//!
//! Where each platform puts it and how it takes the keyboard: [`WindowPopup`](kompoz_ui::window::WindowPopup). A plain window on
//! Wayland (no layer-shell: GNOME) can't take the focus on hover: the compositor gives it as it is clicked.
//!
//! # How it reaches the platform
//!
//! The library installs its own backend as the platform starts ([`TrayBackend`]): a StatusNotifierItem on the
//! session bus on Linux (on a D-Bus connection of its own; its menu the core's dbusmenu,
//! `kompoz_platform::backend::linux::dbusmenu`), an icon of the notification area on Windows (its callbacks through
//! the platform's helper window, `kompoz_platform::backend::windows`), an NSStatusItem on macOS; the headless platform's
//! is a [`RecordingTray`], which tests read. A Tray composed asks the backend to show the icons as they are now (each
//! drawn at [`TRAY_SIZES`] by `kompoz_platform::backend::paint_image`), and keeps the app running while it is there
//! (its host's [`WindowRegistry`](kompoz_ui::window::WindowRegistry) keep-alive: an `application { }` with a tray icon
//! and no window goes on). What the user does with an icon comes back from the backend's thread as a [`TrayEvent`]
//! ([`deliver`]), and runs the Tray's callbacks on the UI thread (its coroutine, woken).
//!
//! The umbrella `kompoz` links it (`kompoz::tray`, the old `kompoz::ui::window` paths kept); an app on the crates
//! directly names it once: `kompoz_platform::link_libraries!(kompoz_tray);`. The tray has no Android or web side.

// (Kotlin's toString() of its enums: `cargo xtask kotlin-index`'s)
mod kotlin_names;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
mod macos;
// (what a status item's click does: tested on every host)
#[cfg(any(target_os = "macos", test))]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod macos_click;
#[cfg(windows)]
mod windows;
// (What the Windows backend decides without Win32, tested on every host.)
#[cfg(all(test, not(windows)))]
#[allow(dead_code)]
#[path = "windows/notification_area.rs"]
mod notification_area;

use kompoz_graphics::IntOffset;
use kompoz_notifications::Notification;
use kompoz_platform::app::{TrayImage, TrayMenuItem};
use kompoz_platform::backend::{menu_item, paint_image};
use kompoz_runtime::{DisposableEffect, SideEffect, kompozable, on_dispose, remember};
use kompoz_ui::draw::Painter;
use kompoz_ui::window::{
    AppIconSource, LocalWindowRegistry, MenuItem, MenuScope, item_at, same_items, set_app_icon_painter,
};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::fmt;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::task::{Poll, Waker};

/// The sizes a tray icon is drawn at (the tray picks the one it needs: 22 dp at 1x, 2x; 16, 24, 32 and 48 for the
/// trays that ask for those).
pub const TRAY_SIZES: [i32; 6] = [16, 22, 24, 32, 44, 48];

/// A tray icon as a backend shows it: its id (what its events name), its pictures (the sizes the tray may ask for),
/// its tooltip, its menu (its items without their callbacks: a click comes back as its path).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct TrayIcon {
    pub id: u64,
    pub images: Vec<TrayImage>,
    pub tooltip: String,
    pub menu: Vec<TrayMenuItem>,
    /// (stage 19) Its action on a single click (the tray's `action_on_single_click`): where the platform's own is a
    /// double click (Windows'); elsewhere a click is already the action.
    pub single_click: bool,
}

/// What the user did with a tray icon, as a backend tells it ([`deliver`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum TrayEvent {
    /// Tray icon `tray` clicked (activated) at `at` (screen coordinates as the platform has them, a panel's anchor:
    /// [`WindowPopup`](kompoz_ui::window::WindowPopup); none where the platform didn't say), or a notification sent
    /// through it clicked: its `on_action`.
    Action { tray: u64, at: Option<IntOffset> },
    /// An item of tray icon `tray`'s menu clicked: where it is, an index at each level (a submenu's items below it).
    MenuItem { tray: u64, path: Vec<usize> },
}

impl TrayEvent {
    /// The tray icon it is for.
    pub fn tray(&self) -> u64 {
        match self {
            TrayEvent::Action { tray, .. } | TrayEvent::MenuItem { tray, .. } => *tray,
        }
    }
}

/// How the tray icons are shown (a platform's backend, the headless platform's [`RecordingTray`], a test's), on the
/// UI thread: what the user does with them told back through [`deliver`], from any thread.
pub trait TrayBackend {
    /// Whether the platform shows tray icons now (Linux: a StatusNotifierWatcher on the session bus).
    fn supported(&self) -> bool;
    /// The app's tray icons as they are now (all of them, each time any came, went or changed): shown, changed or
    /// taken away.
    fn sync(&self, trays: &[TrayIcon]);
    /// A notification of the desktop's, sent through tray icon `tray` (its icon the notification's where its type
    /// is None; a click on it the icon's action).
    fn notify(&self, tray: &TrayIcon, notification: &Notification);
}

/// The headless platform's backend (and a test's): the tray icons and the notifications kept, for tests to read.
#[derive(Default)]
pub struct RecordingTray {
    trays: RefCell<Vec<TrayIcon>>,
    notifications: RefCell<Vec<(u64, Notification)>>,
}

impl RecordingTray {
    /// The tray icons shown now.
    pub fn trays(&self) -> Vec<TrayIcon> {
        self.trays.borrow().clone()
    }
    /// The notifications sent so far, with the tray icon each came through.
    pub fn notifications(&self) -> Vec<(u64, Notification)> {
        self.notifications.borrow().clone()
    }
}

impl TrayBackend for RecordingTray {
    fn supported(&self) -> bool {
        true
    }
    fn sync(&self, trays: &[TrayIcon]) {
        *self.trays.borrow_mut() = trays.to_vec();
    }
    fn notify(&self, tray: &TrayIcon, notification: &Notification) {
        self.notifications.borrow_mut().push((tray.id, notification.clone()));
    }
}

kompoz_runtime::tls::thread_local! {
    /// The backend set (a test's), or made for the platform as it was first needed.
    static BACKEND: RefCell<Option<Rc<dyn TrayBackend>>> = const { RefCell::new(None) };
    /// What makes the platform's backend (set as the platform starts; none: no tray there).
    static SYSTEM: Cell<Option<fn() -> Option<Rc<dyn TrayBackend>>>> = const { Cell::new(None) };
    /// The tray icons composed, in the order they came.
    static TRAYS: RefCell<Vec<Rc<TrayRequest>>> = const { RefCell::new(Vec::new()) };
    /// What the backend was last given: the icons' ids and versions.
    static SYNCED: RefCell<Option<Vec<(u64, u64)>>> = const { RefCell::new(None) };
}

static NEXT: AtomicU64 = AtomicU64::new(1);

fn start(start: &kompoz_platform_sys::library::Start) {
    use kompoz_platform_sys::library::PlatformKind;
    let system: Option<fn() -> Option<Rc<dyn TrayBackend>>> = match start.platform {
        PlatformKind::Headless => Some(|| Some(Rc::new(RecordingTray::default()))),
        #[cfg(target_os = "linux")]
        PlatformKind::Wayland | PlatformKind::X11 => Some(linux::backend),
        #[cfg(windows)]
        PlatformKind::Windows => Some(windows::backend),
        #[cfg(target_os = "macos")]
        PlatformKind::MacOs => Some(macos::backend),
        _ => None,
    };
    SYSTEM.with(|s| s.set(system));
}

/// The platform going: the icons still shown taken away (Windows keeps an icon in the notification area until the
/// mouse passes over it otherwise), the backend let go.
fn stop(_: &kompoz_platform_sys::library::Stop) {
    let shown = SYNCED.with(|s| s.borrow_mut().take()).is_some_and(|key| !key.is_empty());
    if shown && let Some(backend) = BACKEND.with(|b| b.borrow().clone()) {
        backend.sync(&[]);
    }
    TRAYS.with(|t| t.borrow_mut().clear());
    BACKEND.with(|b| *b.borrow_mut() = None);
    SYSTEM.with(|s| s.set(None));
}

kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-tray").on_start(start).on_stop(stop));

/// The tray icons shown by `backend` on this thread from now on (a test's; none: the platform's again, made anew
/// as it is next needed).
pub fn set_tray_backend(backend: Option<Rc<dyn TrayBackend>>) {
    BACKEND.with(|b| *b.borrow_mut() = backend);
    SYNCED.with(|s| *s.borrow_mut() = None);
}

/// The backend showing the tray icons on this thread: the one set, or the platform's (made as it is first needed);
/// none where the platform shows no tray (Android, the web) or none runs.
pub fn tray_backend() -> Option<Rc<dyn TrayBackend>> {
    if let Some(b) = BACKEND.with(|b| b.borrow().clone()) {
        return Some(b);
    }
    let made = SYSTEM.with(Cell::get).and_then(|make| make())?;
    BACKEND.with(|b| *b.borrow_mut() = Some(made.clone()));
    Some(made)
}

/// Whether this platform shows tray icons (Compose Desktop's `isTraySupported`): Linux with a StatusNotifierItem
/// host (KDE; GNOME with the AppIndicator extension), macOS (its status bar), Windows with a taskbar (its
/// notification area); Android and the web show none.
pub fn is_tray_supported() -> bool {
    tray_backend().is_some_and(|b| b.supported())
}

/// The tray icons composed on this thread, in the order they came.
pub fn trays() -> Vec<Rc<TrayRequest>> {
    TRAYS.with(|t| t.borrow().clone())
}

/// The backend given the tray icons as they are now, when any came, went or changed; their states' notifications
/// sent since, each shown once.
fn sync() {
    let requests = trays();
    let Some(backend) = tray_backend() else {
        for r in &requests {
            drop(r.take_notifications()); // (no tray here: Compose's logs them)
        }
        return;
    };
    let key: Vec<(u64, u64)> = requests.iter().map(|r| (r.id, r.version())).collect();
    let changed = SYNCED.with(|s| {
        let mut s = s.borrow_mut();
        let changed = s.as_ref() != Some(&key) && !(s.is_none() && key.is_empty());
        if changed {
            *s = Some(key);
        }
        changed
    });
    let icons: Vec<TrayIcon> = requests.iter().map(|r| r.icon_shown()).collect();
    if changed {
        backend.sync(&icons);
    }
    for (r, icon) in requests.iter().zip(&icons) {
        for n in r.take_notifications() {
            backend.notify(icon, &n);
        }
    }
}

/// What the backends told and no Tray took yet, and the Trays' coroutines waiting for them.
struct Events {
    queue: VecDeque<TrayEvent>,
    waiting: Vec<(u64, Waker)>,
}

static EVENTS: Mutex<Events> = Mutex::new(Events { queue: VecDeque::new(), waiting: Vec::new() });

fn events() -> MutexGuard<'static, Events> {
    EVENTS.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the user did with a tray icon, told by its backend (from any thread): the Tray's callbacks run on the UI
/// thread (its coroutine woken).
pub fn deliver(event: TrayEvent) {
    let wakers: Vec<Waker> = {
        let mut e = events();
        e.queue.push_back(event);
        e.waiting.drain(..).map(|(_, w)| w).collect()
    };
    for w in wakers {
        w.wake();
    }
}

/// The next event for tray icon `tray` (those of icons no longer composed dropped).
async fn next_event(tray: u64) -> TrayEvent {
    std::future::poll_fn(move |cx| {
        let composed: Vec<u64> = TRAYS.with(|t| t.borrow().iter().map(|r| r.id).collect());
        let mut e = events();
        e.queue.retain(|ev| composed.contains(&ev.tray()));
        if let Some(i) = e.queue.iter().position(|ev| ev.tray() == tray) {
            return Poll::Ready(e.queue.remove(i).expect("an event there"));
        }
        e.waiting.retain(|(t, _)| *t != tray);
        e.waiting.push((tray, cx.waker().clone()));
        Poll::Pending
    })
    .await
}

/// The notifications a [`TrayState`] was sent, waiting for the Tray composed with it, and what wakes the app's
/// loop for them.
#[derive(Default)]
struct TrayNotifications {
    pending: RefCell<Vec<Notification>>,
    wake: RefCell<Option<Rc<dyn Fn()>>>,
}

/// A tray icon's state (Compose Desktop's TrayState), for its notifications: [`send_notification`] shows one through
/// the Tray composed with it. From the app's thread (its callbacks, effects).
///
/// [`send_notification`]: TrayState::send_notification
#[derive(Clone, Default)]
pub struct TrayState {
    notifications: Rc<TrayNotifications>,
}

impl PartialEq for TrayState {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.notifications, &other.notifications)
    }
}

impl fmt::Debug for TrayState {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("TrayState").field("pending", &self.notifications.pending.borrow().len()).finish()
    }
}

impl TrayState {
    pub fn new() -> TrayState {
        TrayState::default()
    }

    /// `notification` shown by the Tray composed with this state (at once where it is composed; else as it is).
    pub fn send_notification(&self, notification: Notification) {
        self.notifications.pending.borrow_mut().push(notification);
        let wake = self.notifications.wake.borrow().clone();
        if let Some(w) = wake {
            w();
        }
    }

    /// What was sent and not shown yet, taken.
    pub fn take_notifications(&self) -> Vec<Notification> {
        std::mem::take(&mut *self.notifications.pending.borrow_mut())
    }

    fn set_wake(&self, wake: Option<Rc<dyn Fn()>>) {
        *self.notifications.wake.borrow_mut() = wake;
    }

    fn has_pending(&self) -> bool {
        !self.notifications.pending.borrow().is_empty()
    }
}

/// Compose Desktop's `TrayState()`.
#[allow(non_snake_case)]
pub fn TrayState() -> TrayState {
    TrayState::new()
}

/// A tray icon's state remembered (Compose Desktop's `rememberTrayState`).
#[kompozable]
pub fn remember_tray_state() -> TrayState {
    remember(TrayState::new)
}

/// A tray icon the composition asks for: what the platform shows ([`trays`]).
pub struct TrayRequest {
    id: u64,
    icon: RefCell<Rc<dyn Painter>>,
    tooltip: RefCell<Option<String>>,
    on_action: RefCell<Rc<dyn Fn(Option<IntOffset>)>>,
    menu: RefCell<Vec<MenuItem>>,
    state: RefCell<TrayState>,
    /// (stage 19) Its action on a single click where the platform's is a double click (Windows').
    action_on_single_click: Cell<bool>,
    /// Bumped as what it shows changes.
    version: Cell<u64>,
    /// What the platform was last given of it, and the version it was made at.
    shown: RefCell<Option<(u64, TrayIcon)>>,
}

impl TrayRequest {
    pub fn id(&self) -> u64 {
        self.id
    }
    pub fn icon(&self) -> Rc<dyn Painter> {
        self.icon.borrow().clone()
    }
    pub fn tooltip(&self) -> Option<String> {
        self.tooltip.borrow().clone()
    }
    /// (stage 19) Whether a single click is its action (the tray's `action_on_single_click`).
    pub fn action_on_single_click(&self) -> bool {
        self.action_on_single_click.get()
    }
    /// Its menu's items now.
    pub fn menu(&self) -> Vec<MenuItem> {
        self.menu.borrow().clone()
    }
    /// Bumped as its icon, tooltip or menu changes.
    pub fn version(&self) -> u64 {
        self.version.get()
    }
    /// The icon clicked (activated) at `at` (screen coordinates; none: the platform didn't say): its `on_action`.
    pub fn action(&self, at: Option<IntOffset>) {
        let f = self.on_action.borrow().clone();
        f(at);
    }
    /// Its state's notifications not shown yet, taken.
    pub fn take_notifications(&self) -> Vec<Notification> {
        self.state.borrow().take_notifications()
    }
    /// What the platform shows of it now: its icon drawn at [`TRAY_SIZES`], its menu without its callbacks (made
    /// again as its version changes).
    pub fn icon_shown(&self) -> TrayIcon {
        if let Some((version, icon)) = &*self.shown.borrow()
            && *version == self.version.get()
        {
            return icon.clone();
        }
        let painter = self.icon();
        let icon = TrayIcon {
            id: self.id,
            images: TRAY_SIZES.iter().filter_map(|&s| paint_image(&*painter, s)).collect(),
            tooltip: self.tooltip().unwrap_or_default(),
            menu: self.menu().iter().map(menu_item).collect(),
            single_click: self.action_on_single_click(),
        };
        *self.shown.borrow_mut() = Some((self.version.get(), icon.clone()));
        icon
    }
    /// What the user did with it (on the UI thread): its `on_action`, or its menu's item's `on_click`.
    pub fn handle(&self, event: &TrayEvent) {
        match event {
            TrayEvent::Action { at, .. } => self.action(*at),
            TrayEvent::MenuItem { path, .. } => {
                if let Some(item) = item_at(&self.menu(), path) {
                    item.click();
                }
            }
        }
    }
}

impl fmt::Debug for TrayRequest {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("TrayRequest")
            .field("id", &self.id)
            .field("tooltip", &self.tooltip.borrow())
            .field("menu", &self.menu.borrow())
            .field("version", &self.version.get())
            .finish()
    }
}

/// What [`Tray`]'s `on_action` is: a closure taking where the icon was clicked (`Fn(Option<IntOffset>)`, Kotlin's
/// `{ at -> … }`), or one taking nothing (`Fn()`, Compose Desktop's `() -> Unit`): `M` tells the two apart.
pub trait TrayAction<M> {
    /// The action, called with where the icon was clicked.
    fn into_action(self) -> Rc<dyn Fn(Option<IntOffset>)>;
}

#[doc(hidden)]
pub enum NoPoint {}
#[doc(hidden)]
pub enum ClickedAt {}

impl<F: Fn() + 'static> TrayAction<NoPoint> for F {
    fn into_action(self) -> Rc<dyn Fn(Option<IntOffset>)> {
        Rc::new(move |_| self())
    }
}

impl<F: Fn(Option<IntOffset>) + 'static> TrayAction<ClickedAt> for F {
    fn into_action(self) -> Rc<dyn Fn(Option<IntOffset>)> {
        Rc::new(self)
    }
}

/// [`Tray`]'s `on_action` when none is given: nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct NoTrayAction;

impl TrayAction<NoTrayAction> for NoTrayAction {
    fn into_action(self) -> Rc<dyn Fn(Option<IntOffset>)> {
        Rc::new(|_| {})
    }
}

/// An icon in the system tray (Compose Desktop's `ApplicationScope.Tray`; a composable anywhere here,
/// an `App::run` app's too): `icon` (drawn at the size the tray asks for), `tooltip`, `on_action` as it is clicked
/// (given where, if it takes it: [`TrayAction`]), `menu` its menu's items; `state` sends its notifications. Where no
/// tray is shown nothing is (Compose's: a message in the log). (Inline: a restartable composable keeps its closures
/// as `Fn` of one signature, and `on_action` is either of two; what it reads recomposes its caller.)
///
/// (stage 19) `action_on_single_click`: `on_action` on a single click on Windows, whose notification area's is a
/// double click (Compose Desktop's, AWT's TrayIcon's) — a double click then one action, Enter on the icon still one,
/// the menu on the right click as before. On Linux a single click already is the action (a StatusNotifierItem's
/// `Activate`, which KDE Plasma and the other hosts send on a left click) and macOS's clicks are single (Compose
/// Desktop's there: the left click the menu, the right click the action, the left too without a menu): there it
/// changes nothing.
#[kompozable(inline)]
pub fn Tray<M>(
    icon: Rc<dyn Painter>,
    #[default(remember_tray_state())] state: TrayState,
    #[default(None)] tooltip: Option<String>,
    #[default(NoTrayAction)] on_action: impl TrayAction<M> + 'static,
    #[default(false)] action_on_single_click: bool,
    #[default(|_: &MenuScope| {})] menu: impl Fn(&MenuScope) + 'static,
) {
    let Some(registry) = LocalWindowRegistry.current() else { return };
    let request = remember({
        let (icon, state) = (icon.clone(), state.clone());
        move || {
            Rc::new(TrayRequest {
                id: NEXT.fetch_add(1, Ordering::Relaxed),
                icon: RefCell::new(icon),
                tooltip: RefCell::new(None),
                on_action: RefCell::new(Rc::new(|_| {})),
                menu: RefCell::new(Vec::new()),
                state: RefCell::new(state),
                action_on_single_click: Cell::new(false),
                version: Cell::new(0),
                shown: RefCell::new(None),
            })
        }
    });
    // (The menu's items made as this composes: what they read composes this again.)
    let scope = MenuScope::new();
    menu(&scope);
    let items = scope.take_items();
    // Kept up to date as the caller recomposes: the latest callbacks always (the menu's clicks too), the version
    // bumped only when what is shown changed (the platform shows it again then).
    let changed = !request.icon.borrow().painter_eq(&*icon)
        || *request.tooltip.borrow() != tooltip
        || !same_items(&request.menu.borrow(), &items)
        || request.action_on_single_click.get() != action_on_single_click;
    request.action_on_single_click.set(action_on_single_click);
    *request.icon.borrow_mut() = icon;
    *request.tooltip.borrow_mut() = tooltip;
    *request.on_action.borrow_mut() = on_action.into_action();
    *request.menu.borrow_mut() = items;
    {
        let request = request.clone();
        SideEffect(move || {
            // (stage 20) Its icon the app's where neither the app nor a window gives one (an app of no window: one
            // started in the background), as it is composed: kompoz_ui::window::app_icon.
            set_app_icon_painter(AppIconSource::Tray, request.id, Some(request.icon()));
            if *request.state.borrow() != state {
                request.state.borrow().set_wake(None);
                *request.state.borrow_mut() = state.clone();
            }
            state.set_wake(Some(Rc::new(sync)));
            if changed {
                request.version.set(request.version.get() + 1);
            }
            if changed || state.has_pending() {
                sync(); // (sent before it was composed: shown now)
            }
        });
    }
    let id = request.id;
    {
        let request = request.clone();
        DisposableEffect((), move || {
            TRAYS.with(|t| t.borrow_mut().push(request.clone()));
            registry.hold_keep_alive(id);
            sync();
            on_dispose(move || {
                request.state.borrow().set_wake(None);
                TRAYS.with(|t| t.borrow_mut().retain(|r| r.id != id));
                registry.release_keep_alive(id);
                set_app_icon_painter(AppIconSource::Tray, id, None);
                sync();
            })
        });
    }
    // (What the user does with it, from the backend: its callbacks run here, on the UI thread.)
    kompoz_coroutines::LaunchedEffect(id, async move {
        loop {
            let event = next_event(id).await;
            request.handle(&event);
        }
    });
}
