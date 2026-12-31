//! What the macOS platform's windows share: the application and its delegate (the
//! system's quit, the screens changing, the accent color, the accessibility options, the locale and the time zone
//! changing), the app's menu bar (its app menu and Window menu around the key window's own menus), the events of
//! its own, the loop's wake, the timer that steps the app while AppKit tracks the mouse in a loop of its own
//! (resizing a window, a menu open, a drag), the clipboard, the display kept awake, the Dock's icon (the windows').
//! (Stage 20 WP4c: the tray icons in the status bar are kompoz-tray's, the Notification Center kompoz-notifications'.)
//!
//! Waking from any thread (the hosts' wakers, a display link's thread): Grand Central Dispatch's main queue runs a
//! function that posts an application-defined event, which ends the loop's
//! wait for the next event — the main queue's work runs inside that wait, as the run loop serves it.

#![allow(unsafe_code)]

use super::clipboard::Clipboard;
use super::keyboard;
use super::services;
use super::window::WindowState;
use super::{Route, StepKind, route, sys};
use crate::app::{Event, TrayImage, TrayMenuItem};
use dispatch2::DispatchQueue;
use kompoz_graphics::{Color, Rect};
use kompoz_ui::window::{MenuItemKind, WindowId};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSApplicationTerminateReply, NSEvent,
    NSEventMask, NSEventModifierFlags, NSEventTrackingRunLoopMode, NSEventType, NSMenu, NSMenuItem, NSPasteboard,
    NSSystemColorsDidChangeNotification, NSWindow, NSWorkspace,
    NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification,
};
use objc2_foundation::{
    NSArray, NSCurrentLocaleDidChangeNotification, NSDate, NSDefaultRunLoopMode, NSNotification, NSNotificationCenter,
    NSObjectProtocol, NSPoint, NSRunLoop, NSRunLoopCommonModes, NSString, NSSystemTimeZoneDidChangeNotification,
    NSTimer, NSURL,
};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// How often the app is stepped while AppKit tracks the mouse in a loop of its own (120 Hz).
const TRACKING_STEP: f64 = 1.0 / 120.0;
/// (stage 19) How often the pasteboard's change count is read while the app follows the clipboard (macOS tells no
/// one of its changes).
const CLIPBOARD_POLL: f64 = 0.5;

// ---- Waking the loop ---------------------------------------------------------------------------------------------

/// An application-defined event is on its way to the queue (one at a time is enough).
static POSTED: AtomicBool = AtomicBool::new(false);
/// A host's waker asked (the loop tells the cores: `Event::Wake`).
static WOKEN: AtomicBool = AtomicBool::new(false);

/// The loop's wait ended, from any thread: an application-defined event posted (from the main queue where it
/// isn't the main thread that asks).
pub fn wake_loop() {
    if !POSTED.swap(true, Ordering::AcqRel) {
        if MainThreadMarker::new().is_some() {
            post_wake_event();
        } else {
            DispatchQueue::main().exec_async(post_wake_event);
        }
    }
}

/// On the main thread: the event that ends `nextEventMatchingMask:`'s wait.
fn post_wake_event() {
    POSTED.store(false, Ordering::Release);
    let Some(mtm) = MainThreadMarker::new() else { return };
    let event = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
        NSEventType::ApplicationDefined,
        NSPoint::new(0.0, 0.0),
        NSEventModifierFlags(0),
        0.0,
        0,
        None,
        0,
        0,
        0,
    );
    if let Some(event) = event {
        NSApplication::sharedApplication(mtm).postEvent_atStart(&event, false);
    }
}

/// The hosts' waker: work for the next frame (any thread).
pub fn host_waker() -> Arc<dyn Fn() + Send + Sync> {
    Arc::new(|| {
        WOKEN.store(true, Ordering::Release);
        wake_loop();
    })
}

// ---- The application's delegate ------------------------------------------------------------------------------------

/// The delegate's state: the platform it tells.
pub struct AppIvars {
    shared: Weak<Shared>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; the delegate implements no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "KompozAppDelegate"]
    #[ivars = AppIvars]
    pub struct AppDelegate;

    impl AppDelegate {
        /// The system's accent color (or another of its colors) changed.
        #[unsafe(method(systemColorsChanged:))]
        fn system_colors_changed(&self, _notification: &NSNotification) {
            if let Some(shared) = self.ivars().shared.upgrade() {
                shared.accent_changed();
            }
        }

        /// The accessibility display options changed (reduced motion among them).
        #[unsafe(method(accessibilityDisplayOptionsChanged:))]
        fn accessibility_display_options_changed(&self, _notification: &NSNotification) {
            if let Some(shared) = self.ivars().shared.upgrade() {
                shared.reduce_motion.set(services::reduce_motion());
                shared.push(Route::All, Event::MetricsChanged);
            }
        }

        /// The user's languages or region, or the system's time zone, changed.
        #[unsafe(method(localeChanged:))]
        fn locale_changed(&self, _notification: &NSNotification) {
            services::publish_locale();
            if let Some(shared) = self.ivars().shared.upgrade() {
                shared.push(Route::All, Event::MetricsChanged);
            }
        }

        /// (stage 19) The clipboard's timer: its change count read.
        #[unsafe(method(clipboardTick:))]
        fn clipboard_tick(&self, _timer: &NSTimer) {
            if let Some(shared) = self.ivars().shared.upgrade() {
                shared.clipboard_tick();
            }
        }

        /// The tracking loop's timer: the app stepped.
        #[unsafe(method(trackingTick:))]
        fn tracking_tick(&self, _timer: &NSTimer) {
            if let Some(shared) = self.ivars().shared.upgrade() {
                shared.step(StepKind::Frame);
            }
        }

        /// An item of the app's menus clicked (a window's menu bar's).
        #[unsafe(method(menuItemClicked:))]
        fn menu_item_clicked(&self, item: &NSMenuItem) {
            if let Some(shared) = self.ivars().shared.upgrade() {
                shared.menu_clicked(item.tag());
            }
        }

        /// (stage 20) An item of a context menu of the app's picked.
        #[unsafe(method(contextMenuItemClicked:))]
        fn context_menu_item_clicked(&self, item: &NSMenuItem) {
            if let Some(shared) = self.ivars().shared.upgrade() {
                shared.context_menu_clicked(item.tag());
            }
        }
    }

    // SAFETY: NSObject's protocol, nothing of its own.
    unsafe impl NSObjectProtocol for AppDelegate {}

    // SAFETY: the methods' signatures are NSApplicationDelegate's.
    unsafe impl NSApplicationDelegate for AppDelegate {
        /// The system asks the app to quit (its menu's Quit, logging out): the app's own quit (its state written),
        /// AppKit's cancelled (the loop ends it).
        #[unsafe(method(applicationShouldTerminate:))]
        fn application_should_terminate(&self, _sender: &NSApplication) -> NSApplicationTerminateReply {
            if let Some(shared) = self.ivars().shared.upgrade() {
                shared.push(Route::App, Event::Quit);
                wake_loop();
            }
            NSApplicationTerminateReply::TerminateCancel
        }

        /// (stage 19) The app opened again while it runs (its Dock icon clicked, the Finder or `open` launching it:
        /// macOS starts no second instance of a bundle): a later launch for the app core (the window to the front,
        /// the handlers told); AppKit's own handling too.
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn application_should_handle_reopen(&self, _sender: &NSApplication, _visible: bool) -> bool {
            crate::single_instance::deliver(opened_again(Vec::new()));
            true
        }

        /// (stage 19) Addresses opened with the app (its URL schemes, its documents; the one it was launched with
        /// too): a later launch with them as its arguments (the deep links among them opened).
        #[unsafe(method(application:openURLs:))]
        fn application_open_urls(&self, _sender: &NSApplication, urls: &NSArray<NSURL>) {
            let urls = urls.iter().filter_map(|url| url.absoluteString()).map(|s| s.to_string()).collect();
            crate::single_instance::deliver(opened_again(urls));
        }

        /// The screens changed (one came or went, a resolution, an arrangement).
        #[unsafe(method(applicationDidChangeScreenParameters:))]
        fn application_did_change_screen_parameters(&self, _notification: &NSNotification) {
            if let Some(shared) = self.ivars().shared.upgrade() {
                // (a layer window follows the visible part of the screen it is on)
                let windows: Vec<_> = shared.windows.borrow().clone();
                for window in windows {
                    window.place_layer_window(shared.mtm);
                }
                shared.push(Route::All, Event::MetricsChanged);
            }
        }
    }
);

/// (stage 19) The app opened again (with `urls`), as a later launch: the program, then the addresses.
fn opened_again(urls: Vec<String>) -> kompoz_ui::single_instance::SecondInstance {
    let program = std::env::args().next().unwrap_or_default();
    kompoz_ui::single_instance::SecondInstance {
        args: std::iter::once(program).chain(urls).collect(),
        ..Default::default()
    }
}

impl AppDelegate {
    fn new(mtm: MainThreadMarker, shared: Weak<Shared>) -> Retained<AppDelegate> {
        let this = AppDelegate::alloc(mtm).set_ivars(AppIvars { shared });
        // SAFETY: NSObject's `init` on a freshly allocated object with its ivars set.
        unsafe { msg_send![super(this), init] }
    }
}

// ---- What the windows share -------------------------------------------------------------------------------------

/// What the platform's windows share: the application, its delegate and menus, the windows' states (by their cores'
/// ids), the platform's own events, the stepper of AppKit's tracking loops, the system's theme, accent and motion,
/// the clipboard, the display kept awake.
pub struct Shared {
    pub mtm: MainThreadMarker,
    pub app: Retained<NSApplication>,
    delegate: Retained<AppDelegate>,
    pub(super) windows: RefCell<Vec<Rc<WindowState>>>,
    routed: RefCell<VecDeque<(Route, Event)>>,
    stepper: RefCell<Option<Rc<dyn Fn(StepKind)>>>,
    tracking_timer: RefCell<Option<Retained<NSTimer>>>,
    /// The root core's id.
    app_id: WindowId,
    /// The system's dark appearance, as last read.
    pub dark: Cell<bool>,
    /// The system's accent color (System Settings > Appearance), as last read.
    pub accent: Cell<Option<Color>>,
    /// Reduce motion (Accessibility > Display), as last read: what the hosts' motion duration scale reads.
    pub reduce_motion: Rc<Cell<bool>>,
    pub clipboard: Clipboard,
    /// (stage 19) While the app follows the clipboard: the timer reading its change count, the count last read.
    clipboard_timer: RefCell<Option<Retained<NSTimer>>>,
    clipboard_seen: Cell<isize>,
    /// A microphone and a camera, once looked for.
    pub probed: Cell<Option<(bool, bool)>>,
    /// The power assertion keeping the display awake (some window's host asks).
    awake: Cell<Option<u32>>,
    /// The menu bar's items of the app's own windows by their tags (the tag less one): whose and where.
    menu_items: RefCell<Vec<(WindowId, Vec<usize>)>>,
    /// The window whose menus the menu bar shows, and the menus it was built from.
    menu_shown: RefCell<Option<(WindowId, Vec<TrayMenuItem>)>>,
    /// The app's name (its menus').
    pub app_title: RefCell<String>,
    /// What a drop's handling answered (`Platform::drop_done`), for the drag's source as AppKit asks.
    pub drop_taken: Cell<Option<bool>>,
    /// The windows' icons (`Platform::set_icon`), in the order they were set, and the one the Dock shows.
    icons: RefCell<Vec<(WindowId, TrayImage)>>,
    dock_icon: RefCell<Option<TrayImage>>,
    /// (stage 20) The context menu of the app's asked for and not shown yet (its number: dismissed, it isn't), and
    /// the one shown.
    context_menu_asked: Cell<Option<u64>>,
    context_menu: RefCell<Option<ShownContextMenu>>,
}

/// (stage 20) A context menu of the app's shown: whose window, its number, the menu, each item's path by its tag
/// (the tag less one), the item picked, and whether its tracking ended (its pick may still come).
struct ShownContextMenu {
    window: WindowId,
    id: u64,
    menu: Retained<NSMenu>,
    paths: Vec<Vec<usize>>,
    picked: Option<Vec<usize>>,
    ended: bool,
}

impl Shared {
    /// The application made ready: a regular app (in the Dock, with a menu bar), its delegate,
    /// its menus, launched; the system's notifications followed; the tracking loops' timer; the quit signals caught.
    pub fn connect(mtm: MainThreadMarker, app_id: WindowId, app_title: &str) -> Rc<Shared> {
        let app = NSApplication::sharedApplication(mtm);
        let shared = Rc::new_cyclic(|weak: &Weak<Shared>| Shared {
            mtm,
            app: app.clone(),
            delegate: AppDelegate::new(mtm, weak.clone()),
            windows: RefCell::new(Vec::new()),
            routed: RefCell::new(VecDeque::new()),
            stepper: RefCell::new(None),
            tracking_timer: RefCell::new(None),
            app_id,
            dark: Cell::new(services::dark_mode(&app)),
            accent: Cell::new(services::accent_color()),
            reduce_motion: Rc::new(Cell::new(services::reduce_motion())),
            clipboard: Clipboard::new(),
            clipboard_timer: RefCell::new(None),
            clipboard_seen: Cell::new(0),
            probed: Cell::new(None),
            awake: Cell::new(None),
            menu_items: RefCell::new(Vec::new()),
            menu_shown: RefCell::new(None),
            app_title: RefCell::new(app_title.to_string()),
            drop_taken: Cell::new(None),
            icons: RefCell::new(Vec::new()),
            dock_icon: RefCell::new(None),
            context_menu_asked: Cell::new(None),
            context_menu: RefCell::new(None),
        });
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        // (Each window a window of its own: not merged into another's tabs where the user's setting prefers tabs.)
        NSWindow::setAllowsAutomaticWindowTabbing(false, mtm);
        app.setDelegate(Some(ProtocolObject::from_ref(&*shared.delegate)));
        shared.install_menus(None);
        app.finishLaunching();
        shared.observe();
        // (A timer only in the tracking mode: it fires only while AppKit runs a loop of its own — a window resized, a
        // menu open, a drag — and steps the app meanwhile.)
        // SAFETY: the delegate implements `trackingTick:` taking the timer; the timer keeps the delegate alive.
        let timer = unsafe {
            NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
                TRACKING_STEP,
                &shared.delegate,
                sel!(trackingTick:),
                None,
                true,
            )
        };
        // SAFETY: the main run loop and AppKit's tracking mode (a static string of AppKit's, valid for the process).
        unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSEventTrackingRunLoopMode) };
        *shared.tracking_timer.borrow_mut() = Some(timer);
        sys::catch_quit_signals(wake_loop);
        shared
    }

    /// The system's notifications the delegate hears: the system's colors, the accessibility options, the locale and
    /// the time zone.
    fn observe(&self) {
        let center = NSNotificationCenter::defaultCenter();
        let workspace_center = NSWorkspace::sharedWorkspace().notificationCenter();
        let delegate: &AnyObject = &self.delegate;
        // SAFETY: the delegate implements each selector taking the notification; the names are the frameworks'
        // statics; the observers are removed as the platform closes (`close`), before the delegate goes.
        unsafe {
            center.addObserver_selector_name_object(
                delegate,
                sel!(systemColorsChanged:),
                Some(NSSystemColorsDidChangeNotification),
                None,
            );
            center.addObserver_selector_name_object(
                delegate,
                sel!(localeChanged:),
                Some(NSCurrentLocaleDidChangeNotification),
                None,
            );
            center.addObserver_selector_name_object(
                delegate,
                sel!(localeChanged:),
                Some(NSSystemTimeZoneDidChangeNotification),
                None,
            );
            workspace_center.addObserver_selector_name_object(
                delegate,
                sel!(accessibilityDisplayOptionsChanged:),
                Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
                None,
            );
        }
    }

    /// The platform going: the timer stopped, the notifications no longer heard, the delegate let go, what the app
    /// put on the clipboard given to it in full (its promises can't be kept once the app is gone), the display let
    /// sleep.
    pub fn close(&self) {
        if let Some(timer) = self.tracking_timer.borrow_mut().take() {
            timer.invalidate();
        }
        let delegate: &AnyObject = &self.delegate;
        // SAFETY: the delegate was added as an observer of these centers (`observe`); removing it from all is sound.
        unsafe {
            NSNotificationCenter::defaultCenter().removeObserver(delegate);
            NSWorkspace::sharedWorkspace().notificationCenter().removeObserver(delegate);
        }
        self.app.setDelegate(None);
        self.clipboard.provide_all();
        if let Some(id) = self.awake.take() {
            sys::let_display_sleep(id);
        }
    }

    pub(super) fn set_stepper(&self, stepper: Option<Rc<dyn Fn(StepKind)>>) {
        *self.stepper.borrow_mut() = stepper;
    }

    /// The loop stepped from inside AppKit (a tracking loop's timer, a drop asking for its answer): its stepper
    /// skips a step while one runs.
    pub(crate) fn step(&self, kind: StepKind) {
        let stepper = self.stepper.borrow().clone();
        if let Some(step) = stepper {
            step(kind);
        }
    }

    /// An event of the app's own, the loop woken for it (the system's notifications come on their own time: see
    /// `WindowState::push`). Once per batch.
    /// (stage 19) The clipboard followed (its change count read every `CLIPBOARD_POLL` seconds, in AppKit's loops
    /// too) or no longer.
    pub(super) fn watch_clipboard(&self, watching: bool) {
        let mut timer = self.clipboard_timer.borrow_mut();
        if watching == timer.is_some() {
            return;
        }
        if let Some(timer) = timer.take() {
            timer.invalidate();
            return;
        }
        self.clipboard_seen.set(NSPasteboard::generalPasteboard().changeCount());
        // SAFETY: the delegate implements `clipboardTick:` taking the timer; the timer keeps the delegate alive.
        let made = unsafe {
            NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
                CLIPBOARD_POLL,
                &self.delegate,
                sel!(clipboardTick:),
                None,
                true,
            )
        };
        made.setTolerance(CLIPBOARD_POLL / 2.0);
        // SAFETY: the main run loop and Foundation's common modes (a static string, valid for the process).
        unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&made, NSRunLoopCommonModes) };
        *timer = Some(made);
    }

    /// (stage 19) The pasteboard's change count read: a change told.
    fn clipboard_tick(&self) {
        let now = NSPasteboard::generalPasteboard().changeCount();
        if self.clipboard_seen.replace(now) != now {
            self.push(Route::App, Event::ClipboardChanged);
            wake_loop();
        }
    }

    pub(super) fn push(&self, route: Route, event: Event) {
        let mut routed = self.routed.borrow_mut();
        let first = routed.is_empty();
        routed.push_back((route, event));
        drop(routed);
        if first {
            wake_loop();
        }
    }

    /// The events gathered since, each for its window.
    pub(super) fn take_events(&self) -> Vec<(WindowId, Event)> {
        let routed: Vec<(Route, Event)> = self.routed.borrow_mut().drain(..).collect();
        let windows = self.windows.borrow().clone();
        route(&windows, routed, self.app_id)
    }

    /// The window state of core `id`.
    pub fn window(&self, id: WindowId) -> Option<Rc<WindowState>> {
        self.windows.borrow().iter().find(|w| w.id == id).cloned()
    }

    // ---- The loop's events ----

    /// What is queued handed to AppKit (each window's become its events), without waiting.
    pub(super) fn drain(&self) {
        let past = NSDate::distantPast();
        while let Some(event) = self.next_event(&past) {
            self.dispatch(&event);
        }
        self.after_wait();
    }

    /// Up to `timeout` (none: until something comes) for an event, a wake or the time: what came handed to AppKit.
    pub(super) fn wait(&self, timeout: Option<Duration>) {
        let until = match timeout {
            Some(t) => NSDate::dateWithTimeIntervalSinceNow(t.as_secs_f64()),
            None => NSDate::distantFuture(),
        };
        if let Some(event) = self.next_event(&until) {
            self.dispatch(&event);
        }
        self.after_wait();
    }

    fn next_event(&self, until: &NSDate) -> Option<Retained<NSEvent>> {
        // SAFETY: Foundation's default run loop mode, a static string valid for the process.
        let mode = unsafe { NSDefaultRunLoopMode };
        self.app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(until), mode, true)
    }

    /// An event handed to AppKit: the loop's own wakes dropped; a key's release with Command held to its window
    /// directly (NSApplication keeps those from the window: its key equivalents' releases), else as AppKit sends
    /// events (its menus' key equivalents first).
    fn dispatch(&self, event: &NSEvent) {
        let kind = event.r#type();
        if kind == NSEventType::ApplicationDefined {
            return;
        }
        if kind == NSEventType::KeyUp
            && event.modifierFlags().0 as u64 & keyboard::FLAG_COMMAND != 0
            && let Some(window) = event.window(self.mtm)
        {
            window.sendEvent(event);
            return;
        }
        self.app.sendEvent(event);
    }

    /// After a wait: a host's wake to every window, a quit signal to the app.
    fn after_wait(&self) {
        if WOKEN.swap(false, Ordering::AcqRel) {
            self.push(Route::All, Event::Wake);
        }
        if sys::take_quit_signal() {
            self.push(Route::App, Event::Quit);
        }
    }

    // ---- The system's state ----

    /// The appearance changed (a view saw it): the windows told if the theme did.
    pub fn appearance_changed(&self) {
        let dark = services::dark_mode(&self.app);
        if dark != self.dark.replace(dark) {
            self.push(Route::All, Event::MetricsChanged);
        }
        self.accent_changed(); // (the accent's own notification may not come with it)
    }

    /// The system's colors changed: the windows told if the accent did (`Platform::handled` sets the palettes).
    pub fn accent_changed(&self) {
        let accent = services::accent_color();
        if accent != self.accent.replace(accent) {
            self.push(Route::All, Event::AccentChanged);
        }
    }

    /// The display kept awake while any window's host asks.
    pub fn keep_display_awake(&self) {
        let on = self.windows.borrow().iter().any(|w| w.keeps_display_on());
        match (on, self.awake.get()) {
            (true, None) => self.awake.set(sys::keep_display_awake(&self.app_title.borrow())),
            (false, Some(id)) => {
                sys::let_display_sleep(id);
                self.awake.set(None);
            }
            _ => {}
        }
    }

    // ---- The Dock's icon ----

    /// Window `id`'s icon (none: it has none, or it went): the Dock shows the root window's, else that of the first
    /// window that set one, else the bundle's (a Mac's windows show no icons of their own; a `Window` without one
    /// leaves the others' in the Dock).
    pub fn set_window_icon(&self, id: WindowId, icon: Option<TrayImage>) {
        let mut icons = self.icons.borrow_mut();
        match (icons.iter().position(|(w, _)| *w == id), icon) {
            (Some(i), Some(icon)) => icons[i].1 = icon,
            (None, Some(icon)) => icons.push((id, icon)),
            (Some(i), None) => {
                icons.remove(i);
            }
            (None, None) => {}
        }
        let shown = icons.iter().find(|(w, _)| *w == self.app_id).or(icons.first()).map(|(_, i)| i.clone());
        drop(icons);
        if *self.dock_icon.borrow() == shown {
            return;
        }
        let image = shown.as_ref().and_then(|i| services::image_of_rgba(i.width, i.height, &i.rgba, 0.0));
        // SAFETY: an NSImage (or none, for the bundle's own icon), as the application's icon image may be.
        unsafe { self.app.setApplicationIconImage(image.as_deref()) };
        *self.dock_icon.borrow_mut() = shown;
    }

    // ---- The menu bar ----

    /// The menu bar for the key window: the app menu (hide, quit), then `menus` (a window's menu bar: its id and its
    /// menus; none: the app's own alone), then the Window menu (minimize, zoom, full screen). Built again only when
    /// it changed.
    pub fn install_menus(&self, menus: Option<(WindowId, Vec<TrayMenuItem>)>) {
        {
            let shown = self.menu_shown.borrow();
            if self.app.mainMenu().is_some() && *shown == menus {
                return;
            }
        }
        let mtm = self.mtm;
        let main = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(""));
        main.setAutoenablesItems(false);
        let name = self.app_title.borrow().clone();
        // The app menu.
        let app_menu = submenu(mtm, &name);
        app_menu.addItem(&action_item(mtm, &format!("Hide {name}"), sel!(hide:), "h", keyboard::FLAG_COMMAND));
        app_menu.addItem(&action_item(
            mtm,
            "Hide Others",
            sel!(hideOtherApplications:),
            "h",
            keyboard::FLAG_COMMAND | keyboard::FLAG_OPTION,
        ));
        app_menu.addItem(&action_item(mtm, "Show All", sel!(unhideAllApplications:), "", 0));
        app_menu.addItem(&NSMenuItem::separatorItem(mtm));
        app_menu.addItem(&action_item(mtm, &format!("Quit {name}"), sel!(terminate:), "q", keyboard::FLAG_COMMAND));
        main.addItem(&holder(mtm, &name, &app_menu));
        // The window's own menus.
        let mut table: Vec<(WindowId, Vec<usize>)> = Vec::new();
        if let Some((window, items)) = &menus {
            let mut tag_of = |path: &[usize]| {
                table.push((*window, path.to_vec()));
                table.len() as isize
            };
            for (i, menu) in items.iter().enumerate() {
                main.addItem(&self.menu_item(menu, &[i], sel!(menuItemClicked:), &mut tag_of));
            }
        }
        // The Window menu (AppKit lists the app's windows in it).
        let window_menu = submenu(mtm, "Window");
        window_menu.addItem(&action_item(mtm, "Minimize", sel!(performMiniaturize:), "m", keyboard::FLAG_COMMAND));
        window_menu.addItem(&action_item(mtm, "Zoom", sel!(performZoom:), "", 0));
        window_menu.addItem(&NSMenuItem::separatorItem(mtm));
        window_menu.addItem(&action_item(
            mtm,
            "Enter Full Screen",
            sel!(toggleFullScreen:),
            "f",
            keyboard::FLAG_COMMAND | keyboard::FLAG_CONTROL,
        ));
        main.addItem(&holder(mtm, "Window", &window_menu));
        self.app.setMainMenu(Some(&main));
        self.app.setWindowsMenu(Some(&window_menu));
        *self.menu_items.borrow_mut() = table;
        *self.menu_shown.borrow_mut() = menus;
    }

    /// A menu's item as AppKit's (a window's menu bar's): see [`menu_item`].
    pub(super) fn menu_item(
        &self,
        item: &TrayMenuItem,
        path: &[usize],
        action: Sel,
        tag_of: &mut dyn FnMut(&[usize]) -> isize,
    ) -> Retained<NSMenuItem> {
        menu_item(self.mtm, &self.delegate, item, path, action, tag_of)
    }
}

/// (stage 20 WP4c) A menu's item as AppKit's (a window's menu bar's, a tray icon's — kompoz-tray's, through
/// `kompoz_platform::backend::macos::menu_item`): a submenu with its items, a separator, or an item sending `action`
/// to `target` (its tag what `tag_of` gives for its path: where the click goes), its shortcut a key equivalent,
/// checked as it is, its icon beside it. `target` must implement `action` taking the item, and outlive the menu.
pub fn menu_item(
    mtm: MainThreadMarker,
    target: &AnyObject,
    item: &TrayMenuItem,
    path: &[usize],
    action: Sel,
    tag_of: &mut dyn FnMut(&[usize]) -> isize,
) -> Retained<NSMenuItem> {
    // (Mnemonics aren't macOS's: its menus are reached by their key equivalents and typing their titles.)
    let title = item.text.clone();
    let made = match item.kind {
        MenuItemKind::Separator => return NSMenuItem::separatorItem(mtm),
        MenuItemKind::Menu => {
            let menu = submenu(mtm, &title);
            for (i, child) in item.items.iter().enumerate() {
                let mut at = path.to_vec();
                at.push(i);
                menu.addItem(&menu_item(mtm, target, child, &at, action, tag_of));
            }
            holder(mtm, &title, &menu)
        }
        MenuItemKind::Item | MenuItemKind::Checkbox { .. } | MenuItemKind::RadioButton { .. } => {
            let (key, mask) =
                item.shortcut.as_ref().and_then(|(m, name)| keyboard::key_equivalent(*m, name)).unwrap_or_default();
            let made = action_item(mtm, &title, action, &key, mask);
            // SAFETY: the target implements `action` taking the item and outlives the menu (the caller's word:
            // the delegate's menus are removed from the application before it goes).
            unsafe { made.setTarget(Some(target)) };
            made.setTag(tag_of(path));
            let on = matches!(
                item.kind,
                MenuItemKind::Checkbox { checked: true } | MenuItemKind::RadioButton { selected: true }
            );
            made.setState(if on { 1 } else { 0 });
            made
        }
    };
    made.setEnabled(item.enabled);
    if let Some(icon) = &item.icon
        && let Some(image) = services::image_of_rgba(icon.width, icon.height, &icon.rgba, 16.0)
    {
        made.setImage(Some(&image));
    }
    made
}

impl Shared {
    /// The window whose menus the menu bar shows changed (it became key), or its menus did.
    pub fn menus_changed(&self) {
        let key = self.windows.borrow().iter().find(|w| w.is_key()).cloned();
        let menus = key.and_then(|w| w.menus().map(|m| (w.id, m)));
        self.install_menus(menus);
    }

    /// (stage 20) A context menu of the app's for window `window` (`Platform::show_context_menu`): shown on the main
    /// queue's next turn, out of the app's step (AppKit's tracking loop then runs with the app stepped by the
    /// tracking timer), unless it was dismissed before.
    pub(super) fn show_context_menu(
        self: &Rc<Self>,
        window: WindowId,
        id: u64,
        anchor: Rect,
        dark: bool,
        items: Vec<TrayMenuItem>,
    ) {
        self.context_menu_asked.set(Some(id));
        let job = dispatch2::MainThreadBound::new((Rc::downgrade(self), window, id, anchor, dark, items), self.mtm);
        DispatchQueue::main().exec_async(move || {
            // SAFETY: the main queue's blocks run on the main thread.
            let mtm = unsafe { MainThreadMarker::new_unchecked() };
            let (shared, window, id, anchor, dark, items) = job.into_inner(mtm);
            if let Some(shared) = shared.upgrade() {
                shared.track_context_menu(window, id, anchor, dark, &items);
            }
        });
    }

    /// (stage 20) The context menu asked for, as AppKit shows a view's (`NSMenu`'s
    /// `popUpMenuPositioningItem:atLocation:inView:`): its items as the menu bar's ([`menu_item`]: checks, submenus,
    /// icons, shortcuts as key equivalents), its top left corner at the anchor's bottom left in the window's view
    /// (AppKit keeps it on the screen), in Aqua or Dark Aqua as the app is (`dark`: its night mode applied, whatever
    /// the system's appearance is); then the window's core told the item picked, if any.
    fn track_context_menu(&self, window: WindowId, id: u64, anchor: Rect, dark: bool, items: &[TrayMenuItem]) {
        if self.context_menu_asked.get() != Some(id) {
            return; // (dismissed before it showed)
        }
        self.context_menu_asked.set(None);
        let Some(state) = self.windows.borrow().iter().find(|w| w.id == window).cloned() else { return };
        let Some(view) = state.view() else {
            state.push(Event::ContextMenuClosed { id, picked: None });
            return;
        };
        let menu = submenu(self.mtm, "");
        objc2_app_kit::NSAppearanceCustomization::setAppearance(&*menu, services::appearance(dark).as_deref());
        let mut paths: Vec<Vec<usize>> = Vec::new();
        {
            let mut tag_of = |path: &[usize]| {
                paths.push(path.to_vec());
                paths.len() as isize
            };
            for (i, item) in items.iter().enumerate() {
                let made = menu_item(self.mtm, &self.delegate, item, &[i], sel!(contextMenuItemClicked:), &mut tag_of);
                menu.addItem(&made);
            }
        }
        let shown = ShownContextMenu { window, id, menu: menu.clone(), paths, picked: None, ended: false };
        *self.context_menu.borrow_mut() = Some(shown);
        // (the view's points are the window's, top down: it is flipped)
        let at = NSPoint::new(anchor.left as f64, anchor.bottom as f64);
        let chosen = menu.popUpMenuPositioningItem_atLocation_inView(None, at, Some(&view));
        let mut slot = self.context_menu.borrow_mut();
        let Some(mut shown) = slot.take() else { return }; // (dismissed while it showed)
        if chosen && shown.picked.is_none() {
            shown.ended = true; // (its item's action still to come)
            *slot = Some(shown);
            return;
        }
        drop(slot);
        state.push(Event::ContextMenuClosed { id, picked: shown.picked });
    }

    /// (stage 20) An item of the context menu shown picked (its tag): kept, or told at once where its tracking
    /// ended already.
    fn context_menu_clicked(&self, tag: isize) {
        let mut slot = self.context_menu.borrow_mut();
        let Some(shown) = slot.as_mut() else { return };
        shown.picked = usize::try_from(tag - 1).ok().and_then(|i| shown.paths.get(i).cloned());
        if shown.ended {
            let shown = slot.take().expect("the menu shown");
            drop(slot);
            let state = self.windows.borrow().iter().find(|w| w.id == shown.window).cloned();
            if let Some(state) = state {
                state.push(Event::ContextMenuClosed { id: shown.id, picked: shown.picked });
            }
        }
    }

    /// (stage 20) Context menu `id` closed by the app: not shown if it isn't yet; its tracking cancelled if it is
    /// (nothing told back).
    pub(super) fn dismiss_context_menu(&self, id: u64) {
        if self.context_menu_asked.get() == Some(id) {
            self.context_menu_asked.set(None);
        }
        let shown = self.context_menu.borrow_mut().take_if(|m| m.id == id);
        if let Some(shown) = shown {
            shown.menu.cancelTracking();
        }
    }

    /// An item of a window's menus clicked: to the app core of that window.
    fn menu_clicked(&self, tag: isize) {
        let found = usize::try_from(tag - 1).ok().and_then(|i| self.menu_items.borrow().get(i).cloned());
        if let Some((window, path)) = found {
            self.push(Route::App, Event::MenuBarItem { window, path });
            wake_loop();
        }
    }
}

/// A menu titled `title`, its items enabled as they say.
fn submenu(mtm: MainThreadMarker, title: &str) -> Retained<NSMenu> {
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title));
    menu.setAutoenablesItems(false);
    menu
}

/// The menu bar's (or a menu's) item holding `menu`.
fn holder(mtm: MainThreadMarker, title: &str, menu: &NSMenu) -> Retained<NSMenuItem> {
    let item = NSMenuItem::new(mtm);
    item.setTitle(&NSString::from_str(title));
    item.setSubmenu(Some(menu));
    item
}

/// An item sending `action` (to its target, or the responder chain without one), its key equivalent `key` with
/// the modifier flags `mask` (empty: none).
fn action_item(mtm: MainThreadMarker, title: &str, action: Sel, key: &str, mask: u64) -> Retained<NSMenuItem> {
    // SAFETY: `action` is a selector AppKit's responders (or the delegate, once targeted) implement taking a sender.
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            Some(action),
            &NSString::from_str(key),
        )
    };
    if !key.is_empty() {
        item.setKeyEquivalentModifierMask(NSEventModifierFlags(mask as usize));
    }
    item
}
