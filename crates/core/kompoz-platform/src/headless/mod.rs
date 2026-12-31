//! KompozR's platform without a screen: tests, scripted runs and screenshots, CI.
//! `KOMPOZ_HEADLESS=1` runs an app on it: each window a size and nothing more (the app's, and a `Window`'s each of
//! their own, sharing one loop), the GPU renderer drawing only into their kept frames (or, with
//! `KOMPOZ_HEADLESS_SWAPCHAIN=1`, presenting to a Vulkan headless surface, as a window would: the swapchain's path
//! without a display), no input but a script's (`KOMPOZ_SCRIPT`, "@Title: command" for a `Window`'s), the loop and
//! its timers its own. What its windows are (their titles, sizes, positions, placements) is kept ([`HeadlessShared`])
//! for tests to read (stage 20 WP4c: the tray icons and their notifications by the KompozR library kompoz-tray's
//! recording backend, which it uses on this platform).
//!
//! - `KOMPOZ_SCALE`: px per dp (a phone's 2.625, say); `KOMPOZ_FONT_SCALE`: the system's text size.
//! - `KOMPOZ_HEADLESS_SCREEN=WxH`: the screen's size (points) windows are aligned in (1920x1080), and (stage 20) what
//!   a window maximized or full screen fills (its own size back as it floats again).
//! - (stage 20) `KOMPOZ_HEADLESS_SINGLE_INSTANCE=<group>`: an `App::single_instance` app's headless runs of that group
//!   are a single instance among themselves, apart from the app on the display ([`crate::single_instance`]).
//! - `KOMPOZ_HEADLESS_MENU_BAR=exported|native`: a window's menu bar shown as a desktop's global menu or a
//!   platform's own would (not drawn; the shortcuts KompozR's, or the platform's), not drawn by KompozR.

use crate::app::{
    AppConfig, AppContent, AppCore, AppWindows, Event, LayerSpec, MenuBarShown, Metrics, Platform, TrayImage,
    TrayMenuItem, WindowAction, WindowSpec,
};
use crate::system::{log, preferred_language};
use kompoz_gpu::device::{Backend, NATIVE_BACKEND, SharedSize, Surface};
use kompoz_graphics::Rect;
use kompoz_runtime::clock::Instant;
use kompoz_ui::KompozHost;
use kompoz_ui::clipboard::ClipEntry;
use kompoz_ui::context_menu::PlatformContextMenuStyle;
use kompoz_ui::media_query::MediaInfo;
use kompoz_ui::platform::PlatformCallbacks;
use kompoz_ui::window::{ForeignParent, WindowBackdrop, WindowId, WindowPlacement, WindowPopup, WindowRequest};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
use std::time::Duration;

/// `KOMPOZ_HEADLESS=1`.
pub fn headless_requested() -> bool {
    kompoz_runtime::environment::flag("KOMPOZ_HEADLESS")
}

/// The headless platform's clock: ns since the process first asked.
fn now() -> i64 {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    ORIGIN.get_or_init(Instant::now).elapsed().as_nanos() as i64
}

/// The events posted to the loop, from any thread, each for a window, and what wakes it.
#[derive(Default)]
pub struct EventQueue {
    events: Mutex<VecDeque<(WindowId, Event)>>,
    posted: Condvar,
}

impl EventQueue {
    /// `event` to the main window's core before its next frame, waking the loop.
    pub fn post(&self, event: Event) {
        self.post_to(WindowId::MAIN, event);
    }

    /// `event` to window `window`'s core (the main window's, the app's composition's: the root's).
    pub fn post_to(&self, window: WindowId, event: Event) {
        self.events.lock().unwrap_or_else(|e| e.into_inner()).push_back((window, event));
        self.posted.notify_one();
        #[cfg(target_os = "macos")]
        crate::macos::wake_main_loop();
    }

    /// What was posted, taken.
    pub fn take(&self) -> VecDeque<(WindowId, Event)> {
        std::mem::take(&mut *self.events.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// What was posted for `window`, dropped (it closed).
    fn discard(&self, window: WindowId) {
        self.events.lock().unwrap_or_else(|e| e.into_inner()).retain(|(w, _)| *w != window);
    }

    /// Waits until something is posted, or until `wake_at` (the platform's clock; none: as long as it takes). On the
    /// web it doesn't wait: there is one thread, so nothing could be posted meanwhile (and a page can't block).
    pub fn wait(&self, wake_at: Option<i64>) {
        #[cfg(all(target_family = "wasm", target_os = "unknown"))]
        {
            let _ = wake_at;
        }
        #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
        self.wait_for_post(wake_at);
    }

    #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
    fn wait_for_post(&self, wake_at: Option<i64>) {
        // On macOS the main thread's run loop runs meanwhile, as an app's AppKit loop does: what the system hands the
        // main queue runs (AVFoundation changes its players' states there). A post wakes it.
        #[cfg(target_os = "macos")]
        loop {
            if !self.events.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
                return;
            }
            let timeout = match wake_at {
                Some(at) if at <= now() => return,
                Some(at) => Duration::from_nanos((at - now()) as u64),
                None => Duration::from_secs(3600),
            };
            if !crate::macos::run_main_loop(timeout) {
                // (not the main thread: the condition variable below)
                break;
            }
        }
        let events = self.events.lock().unwrap_or_else(|e| e.into_inner());
        let ready = |q: &mut VecDeque<(WindowId, Event)>| q.is_empty();
        match wake_at {
            None => drop(self.posted.wait_while(events, ready)),
            Some(at) => {
                let timeout = Duration::from_nanos((at - now()).max(0) as u64);
                drop(self.posted.wait_timeout_while(events, timeout, ready));
            }
        }
    }
}

/// A headless window as the app left it (what a test reads).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct HeadlessWindow {
    pub title: String,
    /// Its size, px (its points).
    pub size: (i32, i32),
    /// Where the app put it (points; none: the platform's place).
    pub position: Option<(i32, i32)>,
    pub placement: WindowPlacement,
    pub minimized: bool,
    pub resizable: bool,
    pub always_on_top: bool,
    pub undecorated: bool,
    /// Shown with its alpha (`Window(transparent = true)`).
    pub transparent: bool,
    /// A tray icon's panel (`Window(popup = …)`), as the platform was given it.
    pub popup: Option<WindowPopup>,
    /// A layer of the desktop (`Window(layer = …)`), as the platform was given it (its anchor resolved), or last
    /// placed again.
    pub layer: Option<LayerSpec>,
    /// The times its layer was placed again (`place_layer`: its content's layout direction changed) since it opened.
    pub layer_placed: u32,
    /// Kept out of screenshots (`Modifier.secure_window`).
    pub secure: bool,
    /// `to_front`s asked.
    pub fronted: u32,
    pub icon: Option<TrayImage>,
    /// Its menu bar's menus as the platform was last given them (none: none).
    pub menu_bar: Option<Vec<TrayMenuItem>>,
    /// (stage 20) The context menu of the platform's own shown (`KOMPOZ_HEADLESS_CONTEXT_MENUS`), until it is
    /// dismissed. A test closes it with `Event::ContextMenuClosed`.
    pub context_menu: Option<HeadlessContextMenu>,
    /// (stage 20) The app's night modes its host told it (`set_default_night_mode`), in order.
    pub night_modes: Vec<kompoz_ui::night_mode::NightMode>,
    /// (stage 20) Its backdrop as the platform was last given it (`Window(backdrop = …)`, KompozR's).
    pub backdrop: WindowBackdrop,
    /// (stage 20) An undecorated transparent window's shape as it opened (KompozR's `Window(cornerRadius, shadow)`,
    /// `WindowFrameStyle`): its corners' radius, its shadow, whether KompozR's band resizes it.
    pub corner_radius: kompoz_graphics::Dp,
    pub shadow: Option<kompoz_graphics::ShapeShadow>,
    pub resize_band: bool,
    /// (stage 20) Whether the user minimizes and maximizes it (`Window(minimizable, maximizable)`), as the platform
    /// was last given them.
    pub minimizable: bool,
    pub maximizable: bool,
    /// (stage 20) The window of another process's it is the child of (`Window(foreign_parent)`), as the platform was
    /// last given it.
    pub foreign_parent: Option<ForeignParent>,
}

/// (stage 20) A context menu of the platform's own as a headless window shows it: its number, anchor (points),
/// style, whether it is shown dark (the app's theme, its night mode applied) and its items.
#[derive(Clone, PartialEq, Debug)]
pub struct HeadlessContextMenu {
    pub id: u64,
    pub anchor: Rect,
    pub style: PlatformContextMenuStyle,
    pub dark: bool,
    pub items: Vec<TrayMenuItem>,
}

/// What the headless platform's windows share: the loop's queue, a clipboard of the app's own, the settings given
/// instead of the environment's, which window has the focus, the windows open and the clock (the process's, or one
/// a test holds).
#[derive(Default)]
pub struct HeadlessShared {
    queue: Arc<EventQueue>,
    /// The time a test holds the clock at (none: the process's own).
    held_clock: Cell<Option<i64>>,
    clipboard: RefCell<Option<ClipEntry>>,
    /// (stage 19) The app follows the clipboard: each change told (`ClipboardChanged`).
    watching_clipboard: Cell<bool>,
    options: RefCell<HashMap<String, String>>,
    focused: Cell<Option<WindowId>>,
    windows: RefCell<BTreeMap<WindowId, HeadlessWindow>>,
    /// (stage 20) Whether the windows' backdrops are shown, as a compositor that blurs shows them (a test's).
    blurs: Cell<bool>,
    /// (stage 20) The text actions run (`KOMPOZ_HEADLESS_PROCESS_TEXT`'s): window, number, component, text, editable.
    processed: RefCell<Vec<(WindowId, u64, String, String, bool)>>,
    /// (stage 20) What the windows' title bars asked of them (`Platform::window_action`), in order.
    window_actions: RefCell<Vec<(WindowId, WindowAction)>>,
    /// (stage 21) The times each window was opened (`open_window`), from the first.
    opens: RefCell<BTreeMap<WindowId, u32>>,
}

impl HeadlessShared {
    /// (stage 21) The times window `id` was opened so far (a window opened again — its role changed, the platform's
    /// `Event::ReopenRequest`, picture-in-picture's — counts each time).
    pub fn opens(&self, id: WindowId) -> u32 {
        self.opens.borrow().get(&id).copied().unwrap_or(0)
    }

    /// (stage 20) What the windows' title bars and draggable areas asked of them since the last call
    /// (`Platform::window_action`: what the app core let through), in order.
    pub fn take_window_actions(&self) -> Vec<(WindowId, WindowAction)> {
        std::mem::take(&mut *self.window_actions.borrow_mut())
    }

    /// The clock stopped where it is: the windows' time moves only as [`advance_clock`](Self::advance_clock) says
    /// (a test whose steps would otherwise take real time it checks).
    pub fn hold_clock(&self) {
        self.held_clock.set(Some(self.now()));
    }

    /// A held clock moved on by `by` (one running: held there).
    pub fn advance_clock(&self, by: std::time::Duration) {
        self.held_clock.set(Some(self.now() + by.as_nanos() as i64));
    }

    fn now(&self) -> i64 {
        self.held_clock.get().unwrap_or_else(now)
    }

    /// The windows open, by id.
    pub fn windows(&self) -> BTreeMap<WindowId, HeadlessWindow> {
        self.windows.borrow().clone()
    }
    /// The window titled `title`, if one is open.
    pub fn window_titled(&self, title: &str) -> Option<HeadlessWindow> {
        self.windows.borrow().values().find(|w| w.title == title).cloned()
    }
    /// The window with the focus.
    pub fn focused(&self) -> Option<WindowId> {
        self.focused.get()
    }

    /// (stage 20) The text actions the app ran (`KOMPOZ_HEADLESS_PROCESS_TEXT` lists them), in order: the window,
    /// the action's number, its component, the text and whether it is editable. A test gives an editable text's
    /// result back with `Event::ProcessTextResult` to that window.
    pub fn processed_texts(&self) -> Vec<(WindowId, u64, String, String, bool)> {
        self.processed.borrow().clone()
    }

    fn option(&self, name: &str) -> Option<String> {
        self.options.borrow().get(name).cloned().or_else(|| kompoz_runtime::environment::var(name))
    }

    /// `name` set to `value` instead of the environment's, for all the windows, from now on (as
    /// [`HeadlessPlatform::set_option`], once the platform is the app's: a test changing `KOMPOZ_LAYOUT_DIRECTION`
    /// tells the app (`app_id()`) as well as the windows with `Event::MetricsChanged`, since a window's direction
    /// follows the app root's).
    pub fn set_option(&self, name: &str, value: &str) {
        self.options.borrow_mut().insert(name.to_string(), value.to_string());
    }

    /// (stage 19) Another app put `entry` on the clipboard (none: cleared it): the app told, if it follows the
    /// clipboard (as a desktop's platforms tell it).
    pub fn set_clip_entry_from_another_app(&self, entry: Option<ClipEntry>) {
        *self.clipboard.borrow_mut() = entry.map(|e| e.materialized());
        if self.watching_clipboard.get() {
            self.queue.post_to(WindowId::MAIN, Event::ClipboardChanged);
        }
    }

    /// Whether the app follows the clipboard now.
    pub fn watching_clipboard(&self) -> bool {
        self.watching_clipboard.get()
    }

    /// (stage 20) The windows' backdrops shown from now on (`true`), as a compositor that blurs shows them, or no
    /// longer (its blur turned off): each window woken to follow it.
    pub fn set_blurs(&self, blurs: bool) {
        self.blurs.set(blurs);
        for &id in self.windows.borrow().keys() {
            self.queue.post_to(id, Event::Wake);
        }
    }

    /// The focus to `window`, from the window that had it (each told).
    fn focus(&self, window: WindowId) {
        if let Some(had) = self.focused.replace(Some(window))
            && had != window
            && self.windows.borrow().contains_key(&had)
        {
            self.queue.post_to(had, Event::FocusLost);
        }
        self.queue.post_to(window, Event::FocusGained);
    }
}

/// The callbacks the headless platform gives the host: waking its loop, a clipboard of the app's own.
struct HeadlessCallbacks {
    shared: Rc<HeadlessShared>,
    window: WindowId,
}

impl PlatformCallbacks for HeadlessCallbacks {
    fn waker(&self) -> Option<Arc<dyn Fn() + Send + Sync>> {
        let (queue, window) = (self.shared.queue.clone(), self.window);
        Some(Arc::new(move || queue.post_to(window, Event::Wake)))
    }
    fn get_clip_entry(&self) -> Option<ClipEntry> {
        self.shared.clipboard.borrow().clone()
    }
    fn set_clip_entry(&self, entry: Option<ClipEntry>) {
        *self.shared.clipboard.borrow_mut() = entry.map(|e| e.materialized());
        // (A desktop's clipboard tells its own owner's changes too.)
        if self.shared.watching_clipboard.get() {
            self.shared.queue.post_to(self.window, Event::ClipboardChanged);
        }
    }
    fn watch_clipboard(&self, watching: bool) {
        self.shared.watching_clipboard.set(watching);
    }
    fn clipboard_watch_support(&self) -> kompoz_ui::clipboard_watch::ClipboardWatchSupport {
        kompoz_ui::clipboard_watch::ClipboardWatchSupport::InBackground
    }
    /// (stage 20) Kept as the window's (`HeadlessWindow::night_modes`) for a test.
    fn night_mode_changed(&self, mode: kompoz_ui::night_mode::NightMode) {
        if let Some(w) = self.shared.windows.borrow_mut().get_mut(&self.window) {
            w.night_modes.push(mode);
        }
    }
    /// (stage 20) None, unless `KOMPOZ_HEADLESS_PROCESS_TEXT` lists some: `label=component`, separated by commas.
    fn process_text_actions(&self) -> Vec<kompoz_ui::context_menu::ProcessTextAction> {
        let listed = self.shared.option("KOMPOZ_HEADLESS_PROCESS_TEXT").unwrap_or_default();
        listed
            .split(',')
            .filter_map(|action| action.split_once('='))
            .map(|(label, component)| kompoz_ui::context_menu::ProcessTextAction {
                label: label.trim().to_string(),
                component: component.trim().to_string(),
            })
            .collect()
    }
    /// (stage 20) Kept for the test (`HeadlessShared::processed_texts`): started if it is one listed.
    fn process_text(
        &self,
        id: u64,
        action: &kompoz_ui::context_menu::ProcessTextAction,
        text: &str,
        editable: bool,
    ) -> bool {
        if !self.process_text_actions().contains(action) {
            return false;
        }
        let run = (self.window, id, action.component.clone(), text.to_string(), editable);
        self.shared.processed.borrow_mut().push(run);
        true
    }
}

/// The headless platform: a window that is its size, shown and focused at once, as one on a screen would be; the
/// app's other windows ([`for_window`](HeadlessPlatform::for_window)) share its loop, clipboard and settings.
pub struct HeadlessPlatform {
    shared: Rc<HeadlessShared>,
    window: WindowId,
    /// The window's size: its pixels are its points.
    size: SharedSize,
    /// (stage 20) Its size as it floated, while it is maximized or full screen (filling the screen): what it goes
    /// back to.
    floating_size: Option<(i32, i32)>,
}

impl HeadlessPlatform {
    /// The main window's.
    pub fn new() -> HeadlessPlatform {
        HeadlessPlatform {
            shared: Rc::new(HeadlessShared::default()),
            window: WindowId::MAIN,
            size: SharedSize::new((1, 1)),
            floating_size: None,
        }
    }

    /// Window `window`'s, sharing this one's loop, clipboard and settings.
    pub fn for_window(&self, window: WindowId) -> HeadlessPlatform {
        HeadlessPlatform { shared: self.shared.clone(), window, size: SharedSize::new((1, 1)), floating_size: None }
    }

    /// `name` set to `value` instead of the environment's (a test's `KOMPOZ_SCRIPT`), for all its windows.
    pub fn set_option(&mut self, name: &str, value: &str) {
        self.shared.options.borrow_mut().insert(name.to_string(), value.to_string());
    }

    /// Its events' queue (a test posts to it as a window system would).
    pub fn queue(&self) -> Arc<EventQueue> {
        self.shared.queue.clone()
    }

    /// What its windows share (what a test reads).
    pub fn shared(&self) -> Rc<HeadlessShared> {
        self.shared.clone()
    }

    /// Its window's id.
    pub fn window_id(&self) -> WindowId {
        self.window
    }

    fn post(&self, event: Event) {
        self.shared.queue.post_to(self.window, event);
    }

    fn with_window(&self, f: impl FnOnce(&mut HeadlessWindow)) {
        if let Some(w) = self.shared.windows.borrow_mut().get_mut(&self.window) {
            f(w);
        }
    }
}

impl Default for HeadlessPlatform {
    fn default() -> Self {
        HeadlessPlatform::new()
    }
}

impl Platform for HeadlessPlatform {
    fn option(&self, name: &str) -> Option<String> {
        self.shared.option(name)
    }

    fn log(&self, message: &str) {
        log(message);
    }

    fn now(&self) -> i64 {
        self.shared.now()
    }

    fn set_window_secure(&mut self, on: bool) {
        if let Some(w) = self.shared.windows.borrow_mut().get_mut(&self.window) {
            w.secure = on;
        }
    }

    /// The target's own: Vulkan, Metal on Apple's systems, WebGPU on the web;
    /// (stage 19) on Windows Vulkan and Direct3D 11, (stage 20) on Linux, Android and the web OpenGL ES 3 / WebGL 2
    /// where kompoz-gpu-gles registered it, in the platform's order — but OpenGL ES never first: headless runs are
    /// the tests' and the shots', whose pictures are the native backend's (lavapipe's, where Linux's order would
    /// take OpenGL ES before the CPU's Vulkan); OpenGL ES where that fails, or chosen (`KOMPOZ_GPU=gles`).
    fn backends(&self) -> Vec<Backend> {
        let mut order = kompoz_gpu::device::platform_auto_order();
        if order.first() == Some(&Backend::Gles) {
            order.rotate_left(1);
        }
        order
    }

    /// The window is its size (a dp a pixel), given the focus (the one that had it told it lost it), at
    /// its place if it says; what the device needs: nothing (it draws only into textures), or on Vulkan a headless
    /// surface to present to (`KOMPOZ_HEADLESS_SWAPCHAIN=1`).
    fn open_window(&mut self, window: &WindowSpec, backend: Backend) -> Result<Surface, String> {
        let gles =
            cfg!(any(target_os = "linux", target_os = "android", target_family = "wasm")) && backend == Backend::Gles;
        if backend != NATIVE_BACKEND && !(cfg!(windows) && backend == Backend::D3D11) && !gles {
            return Err(format!("the headless platform has no {} backend", backend.name()));
        }
        let mut size = (window.width.0.round().max(1.0) as i32, window.height.0.round().max(1.0) as i32);
        // (opened maximized or full screen: the screen's size, its own kept for when it floats)
        self.floating_size = None;
        if window.placement != WindowPlacement::Floating
            && let Some(screen) = self.screen_size()
        {
            self.floating_size = Some(size);
            size = screen;
        }
        self.size.set(size);
        *self.shared.opens.borrow_mut().entry(self.window).or_default() += 1;
        self.shared.windows.borrow_mut().insert(
            self.window,
            HeadlessWindow {
                title: window.title.clone(),
                size,
                position: window.position.map(|(x, y)| (x.0.round() as i32, y.0.round() as i32)),
                placement: window.placement,
                minimized: window.minimized,
                resizable: window.resizable,
                always_on_top: window.always_on_top,
                undecorated: window.undecorated,
                transparent: window.transparent,
                popup: window.popup,
                layer: window.layer,
                layer_placed: 0,
                secure: false,
                fronted: 0,
                icon: None,
                menu_bar: None,
                context_menu: None,
                night_modes: Vec::new(),
                backdrop: window.backdrop,
                corner_radius: window.corner_radius,
                shadow: window.shadow.clone(),
                resize_band: window.resize_band,
                minimizable: window.minimizable,
                maximizable: window.maximizable,
                foreign_parent: window.foreign_parent.clone(),
            },
        );
        let drawable = self.size.clone();
        #[cfg_attr(any(target_family = "wasm", target_vendor = "apple"), allow(unused_mut))]
        let mut surface = Surface { drawable_size: Some(Box::new(move || drawable.get())), ..Surface::default() };
        #[cfg(not(any(target_family = "wasm", target_vendor = "apple")))]
        if !gles && self.option("KOMPOZ_HEADLESS_SWAPCHAIN").is_some_and(|v| v == "1") {
            surface.vulkan = Some(kompoz_gpu::device::vulkan::headless_surface());
        }
        if window.minimized {
            self.post(Event::Minimized);
        } else if window.focusable {
            self.shared.focus(self.window);
        }
        for e in [Event::Shown, Event::Resized] {
            self.post(e);
        }
        Ok(surface)
    }

    fn close_window(&mut self) {
        self.shared.queue.discard(self.window);
        self.shared.windows.borrow_mut().remove(&self.window);
        if self.shared.focused.get() == Some(self.window) {
            self.shared.focused.set(None);
        }
    }

    fn show_error(&mut self, message: &str) {
        log(message);
    }

    fn metrics(&self) -> Metrics {
        let (w, h) = self.size.get();
        let number = |name: &str| self.option(name).and_then(|v| v.trim().parse::<f32>().ok());
        Metrics {
            pixel_width: w,
            pixel_height: h,
            point_width: w,
            point_height: h,
            scale: number("KOMPOZ_SCALE").filter(|s| *s > 0.0).unwrap_or(1.0),
            font_scale: number("KOMPOZ_FONT_SCALE").map_or(1.0, |s| s.max(0.5)),
            safe_area: Some(Rect::new(0.0, 0.0, w as f32, h as f32)),
            language: preferred_language().unwrap_or_default(),
            ..Metrics::default()
        }
    }

    fn pixel_size(&self) -> (i32, i32) {
        self.size.get()
    }

    fn set_window_size(&mut self, width: i32, height: i32) {
        let size = (width.max(1), height.max(1));
        self.size.set(size);
        self.with_window(|w| w.size = size);
        self.post(Event::Resized);
    }

    /// No pointer, keyboard, microphone or camera.
    fn media(&mut self, _: bool) -> MediaInfo {
        MediaInfo::default()
    }

    fn attach(&mut self, _: &KompozHost) -> Rc<dyn PlatformCallbacks> {
        Rc::new(HeadlessCallbacks { shared: self.shared.clone(), window: self.window })
    }

    fn composed(&mut self, _: &KompozHost, _: bool, _: i64) {}

    fn set_title(&mut self, title: &str) {
        self.with_window(|w| w.title = title.to_string());
    }

    fn set_clip_entry_from_another_app(&mut self, entry: Option<ClipEntry>) -> bool {
        self.shared.set_clip_entry_from_another_app(entry);
        true
    }

    /// As a window manager would: told back (minimized, restored).
    fn set_minimized(&mut self, minimized: bool) {
        let mut was = false;
        self.with_window(|w| was = std::mem::replace(&mut w.minimized, minimized));
        if was != minimized {
            self.post(if minimized { Event::Minimized } else { Event::Restored });
        }
    }

    /// (stage 20) As a window manager would: maximized or full screen it fills the screen (`KOMPOZ_HEADLESS_SCREEN`:
    /// a headless screen has no panels), floating again it has its size back; its new size told (`Resized`), read
    /// back as a window's on a screen is ([`window_placement`](Platform::window_placement), the window's
    /// [`HeadlessWindow`]).
    fn set_placement(&mut self, placement: WindowPlacement) {
        let mut was = placement;
        self.with_window(|w| was = std::mem::replace(&mut w.placement, placement));
        let size = match (was, placement) {
            (_, WindowPlacement::Floating) => self.floating_size.take(),
            (WindowPlacement::Floating, _) => {
                self.floating_size = Some(self.size.get());
                self.screen_size()
            }
            _ => None, // (from one that fills the screen to the other)
        };
        if let Some(size) = size
            && size != self.size.get()
        {
            self.size.set(size);
            self.with_window(|w| w.size = size);
            self.post(Event::Resized);
        }
        if placement == WindowPlacement::Maximized {
            self.post(Event::Maximized);
        }
    }

    fn set_position(&mut self, x: i32, y: i32) {
        self.with_window(|w| w.position = Some((x, y)));
    }

    /// Restored if it is minimized, the focus given to it.
    fn to_front(&mut self) {
        let mut was = false;
        self.with_window(|w| {
            w.fronted += 1;
            was = std::mem::take(&mut w.minimized);
        });
        if was {
            self.post(Event::Restored);
        }
        self.shared.focus(self.window);
    }

    fn set_resizable(&mut self, resizable: bool) {
        self.with_window(|w| w.resizable = resizable);
    }

    fn set_always_on_top(&mut self, on_top: bool) {
        self.with_window(|w| w.always_on_top = on_top);
    }

    /// (stage 20) Kept for a test ([`HeadlessShared::take_window_actions`]); nothing done.
    fn window_action(&mut self, action: WindowAction, _x: f32, _y: f32) {
        self.shared.window_actions.borrow_mut().push((self.window, action));
    }

    fn set_window_buttons(&mut self, minimizable: bool, maximizable: bool) {
        self.with_window(|w| (w.minimizable, w.maximizable) = (minimizable, maximizable));
    }

    fn set_foreign_parent(&mut self, parent: Option<&ForeignParent>) {
        self.with_window(|w| w.foreign_parent = parent.cloned());
    }

    /// Kept for a test ([`HeadlessWindow::layer`], counted in `layer_placed`), for a window opened as a layer.
    fn place_layer(&mut self, layer: &LayerSpec) {
        self.with_window(|w| {
            if w.layer.is_some() {
                w.layer = Some(*layer);
                w.layer_placed += 1;
            }
        });
    }

    fn set_backdrop(&mut self, backdrop: &WindowBackdrop) {
        self.with_window(|w| w.backdrop = *backdrop);
    }

    /// (stage 20) As a test's compositor does ([`HeadlessShared::set_blurs`]), for a window with a backdrop.
    fn backdrop_shown(&self) -> bool {
        self.shared.blurs.get() && self.shared.windows.borrow().get(&self.window).is_some_and(|w| !w.backdrop.is_none())
    }

    fn set_icon(&mut self, icon: Option<&TrayImage>) {
        self.with_window(|w| w.icon = icon.cloned());
    }

    /// Kept; drawn by KompozR unless `KOMPOZ_HEADLESS_MENU_BAR` says the platform shows it.
    fn set_menu_bar(&mut self, menus: Option<&[TrayMenuItem]>) -> MenuBarShown {
        self.with_window(|w| w.menu_bar = menus.map(<[TrayMenuItem]>::to_vec));
        match self.option("KOMPOZ_HEADLESS_MENU_BAR").as_deref() {
            Some("exported") => MenuBarShown::Exported,
            Some("native") => MenuBarShown::Native,
            _ => MenuBarShown::Drawn,
        }
    }

    /// (stage 20) None, unless `KOMPOZ_HEADLESS_CONTEXT_MENUS` says the platform shows them: `menu`, `toolbar`
    /// (a floating toolbar, as Android's) or `both`.
    fn shows_context_menus(&self, style: PlatformContextMenuStyle) -> bool {
        match self.option("KOMPOZ_HEADLESS_CONTEXT_MENUS").as_deref() {
            Some("both") => true,
            Some("menu") => style == PlatformContextMenuStyle::Menu,
            Some("toolbar") => style == PlatformContextMenuStyle::FloatingToolbar,
            _ => false,
        }
    }

    /// (stage 20) Kept as the window's (`HeadlessWindow::context_menu`) until dismissed or closed by a test.
    fn show_context_menu(
        &mut self,
        id: u64,
        anchor: Rect,
        style: PlatformContextMenuStyle,
        dark: bool,
        items: &[TrayMenuItem],
    ) {
        let items = items.to_vec();
        self.with_window(|w| w.context_menu = Some(HeadlessContextMenu { id, anchor, style, dark, items }));
    }

    fn dismiss_context_menu(&mut self, id: u64) {
        self.with_window(|w| {
            w.context_menu.take_if(|m| m.id == id);
        });
    }

    fn window_position(&self) -> Option<(i32, i32)> {
        self.shared.windows.borrow().get(&self.window).and_then(|w| w.position)
    }

    fn window_placement(&self) -> Option<WindowPlacement> {
        self.shared.windows.borrow().get(&self.window).map(|w| w.placement)
    }

    /// `KOMPOZ_HEADLESS_SCREEN=WxH`, else 1920 by 1080.
    fn screen_size(&self) -> Option<(i32, i32)> {
        let asked = self.option("KOMPOZ_HEADLESS_SCREEN").and_then(|v| {
            let (w, h) = v.trim().split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        });
        Some(asked.unwrap_or((1920, 1080)))
    }
}

/// Runs the core's loop on the headless platform (or one built on it, posting to `queue`) until the app quits:
/// the events posted handled, the pause until the next frame is due the host's for work
/// between frames, a frame, then (with nothing to animate) a wait for an event, a wake or the next coroutine delay.
/// One core alone (its `Window`s aren't opened: [`run_windows`] opens them).
///
/// On the web, where nothing may block, it doesn't sleep nor wait: a headless run there goes through to its end at
/// once, frame after frame (a script's, a test's), as a batch.
pub fn run_core<P: Platform>(core: &mut AppCore<P>, queue: &EventQueue) {
    loop {
        for (_, e) in queue.take() {
            if e != Event::Wake {
                core.handle(&e); // (a wake only ends the wait)
            }
        }
        pace(core.frame_due(), |budget| core.idle(budget));
        let next = core.frame(None);
        if next.quit {
            break;
        }
        if !next.busy {
            queue.wait(next.wake_at);
        }
    }
    core.quit();
}

/// Until `due` (none: now): the time the cores' for work between frames (`idle`), then slept away.
fn pace(due: Option<i64>, mut idle: impl FnMut(i64)) {
    let Some(due) = due else { return };
    let at = now();
    if at < due {
        idle(due - at);
        #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
        {
            let at = now();
            if at < due {
                std::thread::sleep(Duration::from_nanos((due - at) as u64));
            }
        }
    }
}

/// Runs the app's cores ([`AppWindows`]: its root and its `Window`s') on the headless platform until the app quits:
/// the events posted handed to the cores of their windows, the windows synced with their requests, a frame of each
/// (paced to the earliest due), synced again, then (with nothing to animate) a wait.
pub fn run_windows<P: Platform>(windows: &mut AppWindows<P>, queue: &EventQueue) {
    loop {
        for (id, e) in queue.take() {
            if e != Event::Wake {
                windows.handle(id, &e);
            }
        }
        windows.sync();
        let due = windows.cores_mut().iter().map(|c| c.frame_due()).collect::<Option<Vec<_>>>();
        let due = due.and_then(|d| d.into_iter().min());
        pace(due, |budget| {
            for core in windows.cores_mut() {
                core.idle(budget);
            }
        });
        let (mut busy, mut wake_at, mut quit) = (false, None::<i64>, false);
        // (The root first: a script's "@Title: command" reaches its window in the same round.)
        let next = windows.app_mut().frame(None);
        windows.sync();
        for next in std::iter::once(next).chain(windows.window_cores_mut().map(|c| c.frame(None)).collect::<Vec<_>>()) {
            busy |= next.busy;
            quit |= next.quit;
            wake_at = match (wake_at, next.wake_at) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
        }
        windows.sync();
        if quit || windows.quitting() {
            break;
        }
        if !busy {
            queue.wait(wake_at);
        }
    }
    windows.quit();
}

/// The app's cores on the headless platform: its root on `platform` (its window the main one, or the app's
/// composition's without one), each `Window` on a window of its own sharing it.
pub fn headless_windows(
    platform: HeadlessPlatform,
    config: &AppConfig,
    content: &AppContent,
) -> AppWindows<HeadlessPlatform> {
    let base = platform.for_window(WindowId::MAIN);
    let platform = match content {
        AppContent::Application(_) => platform.for_window(WindowId::APPLICATION),
        AppContent::Window(_) => platform,
    };
    let core = content.core(platform, config);
    AppWindows::new(core, Box::new(move |r: &WindowRequest| Some(base.for_window(r.id()))))
}

/// The app on the headless platform, until it quits: what the program returns.
pub fn run_headless(config: &AppConfig, content: AppContent) -> ExitCode {
    // (stage 19: the user's folders as on the platform: the files are the machine's)
    #[cfg(target_os = "macos")]
    crate::macos::shell::install_files();
    #[cfg(windows)]
    crate::windows::shell::install_files();
    // (stage 20: the KompozR libraries' installers — each linked or added library's start hook, after the
    // platform's own services, before the first window: kompoz_platform_sys::library)
    kompoz_platform_sys::library::start_libraries(kompoz_platform_sys::library::Start::new(
        kompoz_platform_sys::library::PlatformKind::Headless,
    ));
    let platform = HeadlessPlatform::new();
    let queue = platform.queue();
    let mut windows = headless_windows(platform, config, &content);
    if !windows.start() {
        kompoz_platform_sys::library::stop_libraries(kompoz_platform_sys::library::PlatformKind::Headless);
        return ExitCode::FAILURE;
    }
    run_windows(&mut windows, &queue);
    drop(windows);
    kompoz_platform_sys::library::stop_libraries(kompoz_platform_sys::library::PlatformKind::Headless);
    ExitCode::SUCCESS
}
