//! The app's windows together: the app's root core (the main window's, or the app's composition's
//! without a window) and a core for each `Window` its compositions ask for, each on a platform window of its own
//! (made by the platform's factory, a handle on its shared connection), opened as its request comes and is shown,
//! kept up to date both ways, hidden and shown again, closed as it goes; the windows' compositions' own `Window`s
//! too. Events are routed to the core of the window they are for ([`WindowId`]); a script's "@Title: command"s to the
//! window of that title; while the app's script runs in virtual time, its windows' frames follow its clock. (Stage
//! 20 WP4c: the app's tray icons are the KompozR library kompoz-tray's; what keeps an `application { }` running
//! besides its windows is each host's [`WindowRegistry`](kompoz_ui::window::WindowRegistry)'s keep-alive.)
//!
//! The platform's loop owns it: it hands it the events it read by window, asks each core for its frames as its
//! windows are ready for them, and calls [`sync`](AppWindows::sync) between frames.

use super::app_core::paint_image;
use super::{AppCore, Event, Platform, TrayMenuItem};
use crate::system::log;
use kompoz_ui::input::{Key, KeyModifiers};
use kompoz_ui::window::{
    ApplicationControl, MenuItem, MenuItemKind, WindowId, WindowLayer, WindowPopup, WindowRequest,
    set_application_control,
};
use std::cell::Cell;
use std::rc::Rc;

/// What makes a platform window for a `Window` (a handle on the platform's connection, for the request's id): none
/// where it can't be made, or the platform gives an app one window (Android, the web).
pub type MakeWindow<P> = Box<dyn FnMut(&WindowRequest) -> Option<P>>;

/// What a `Window` is among the windows: a window of its own, a tray icon's panel (`popup`) or a layer of the desktop
/// (`layer`). Read as it opens: given another, the window is opened again (a request changed is a new one: one tried
/// again where it couldn't be opened).
/// A layer as the app asked for it: its anchor resolved by its content's layout direction is not part of it (the
/// direction changing moves the window, `AppCore::sync_window`, not opening it again).
#[derive(Clone, Copy, PartialEq, Debug)]
struct Role {
    popup: Option<WindowPopup>,
    layer: Option<WindowLayer>,
}

impl Role {
    fn of(request: &WindowRequest) -> Role {
        let p = request.properties();
        Role { popup: p.popup, layer: p.layer }
    }
}

/// A `Window` open: its request, the role it was opened with, its core.
struct Open<P: Platform> {
    request: Rc<WindowRequest>,
    role: Role,
    core: AppCore<P>,
}

/// What `exit_application` reaches on the app's thread.
struct Control {
    exit: Rc<Cell<bool>>,
    wake: Option<kompoz_ui::HostHandle>,
}

impl ApplicationControl for Control {
    fn exit(&self) {
        self.exit.set(true);
        if let Some(h) = &self.wake {
            h.wake();
        }
    }
}

/// The app's cores: its root's and its `Window`s'.
pub struct AppWindows<P: Platform> {
    /// The windows open, in the order they came (closed before the root goes: its renderer draws the app's
    /// bitmaps).
    windows: Vec<Open<P>>,
    app: AppCore<P>,
    /// Requests whose window couldn't be made: not tried again while they last.
    failed: Vec<(WindowId, Role)>,
    make: MakeWindow<P>,
}

impl<P: Platform> AppWindows<P> {
    /// The app's cores, its root `app` (not started), its `Window`s' platform windows made by `make`.
    pub fn new(app: AppCore<P>, make: MakeWindow<P>) -> AppWindows<P> {
        AppWindows { windows: Vec::new(), app, failed: Vec::new(), make }
    }

    /// The root core started, `exit_application` reaching it;
    /// false if the app can't run.
    pub fn start(&mut self) -> bool {
        if !self.app.start() {
            return false;
        }
        set_application_control(Some(Rc::new(Control {
            exit: self.app.exit_flag(),
            wake: self.app.host().map(|h| h.handle()),
        })));
        true
    }

    /// The root core (the main window's, or the app's composition's).
    pub fn app(&self) -> &AppCore<P> {
        &self.app
    }

    pub fn app_mut(&mut self) -> &mut AppCore<P> {
        &mut self.app
    }

    /// The id the root's events come with: the main window's, or the app's composition's.
    pub fn app_id(&self) -> WindowId {
        if self.app.is_application() { WindowId::APPLICATION } else { WindowId::MAIN }
    }

    /// The ids of the app's cores, the root's first.
    pub fn ids(&self) -> Vec<WindowId> {
        std::iter::once(self.app_id()).chain(self.windows.iter().map(|w| w.request.id())).collect()
    }

    /// The core of window `id` (the root's for the main window's or the app's id).
    pub fn core(&self, id: WindowId) -> Option<&AppCore<P>> {
        if id == WindowId::MAIN || id == WindowId::APPLICATION {
            return Some(&self.app);
        }
        self.windows.iter().find(|w| w.request.id() == id).map(|w| &w.core)
    }

    pub fn core_mut(&mut self, id: WindowId) -> Option<&mut AppCore<P>> {
        if id == WindowId::MAIN || id == WindowId::APPLICATION {
            return Some(&mut self.app);
        }
        self.windows.iter_mut().find(|w| w.request.id() == id).map(|w| &mut w.core)
    }

    /// The `Window`s' cores, in the order they came.
    pub fn window_cores_mut(&mut self) -> impl Iterator<Item = &mut AppCore<P>> {
        self.windows.iter_mut().map(|w| &mut w.core)
    }

    /// All the cores, the root's first.
    pub fn cores_mut(&mut self) -> Vec<&mut AppCore<P>> {
        let mut all = vec![&mut self.app];
        all.extend(self.windows.iter_mut().map(|w| &mut w.core));
        all
    }

    /// An event for window `id`: to its core (a menu bar's item to the window it is in); one for a window that went
    /// is dropped.
    pub fn handle(&mut self, id: WindowId, event: &Event) {
        match event {
            // (A menu bar's item: to the window it is in, whichever platform window it came through.)
            Event::MenuBarItem { window, .. } => {
                if let Some(core) = self.core_mut(*window) {
                    core.handle(event);
                }
            }
            _ => {
                if let Some(core) = self.core_mut(id) {
                    core.handle(event);
                }
            }
        }
    }

    /// The hosts' requests, the root's first, then each open window's (in the order they came).
    fn wanted(&self) -> Vec<Rc<WindowRequest>> {
        let mut wanted = Vec::new();
        let hosts = std::iter::once(&self.app).chain(self.windows.iter().map(|w| &w.core));
        for core in hosts {
            if let Some(host) = core.host() {
                wanted.extend(host.window_registry().windows());
            }
        }
        wanted
    }

    /// Whether a host's composition keeps the app running without a window (a tray icon's: its keep-alive), or (stage
    /// 20) the app's composition has a coroutine running (Compose Desktop's active composition: a `LaunchedEffect`'s).
    fn kept_alive(&self) -> bool {
        let hosts = std::iter::once(&self.app).chain(self.windows.iter().map(|w| &w.core));
        self.app.effects_running()
            || hosts.filter_map(|core| core.host()).any(|host| host.window_registry().keeps_alive())
    }

    /// Between frames: the windows as their requests are now — those gone closed, the
    /// new ones (shown) opened, each kept up to date (shown or hidden, its title, state and parameters, secure with
    /// the window that opened it), a script's "@Title: command"s handed on, the windows' frames on the app's virtual
    /// clock while its script runs.
    pub fn sync(&mut self) {
        let wanted = self.wanted();
        let is_wanted = |id: WindowId| wanted.iter().any(|r| r.id() == id);
        let mut i = self.windows.len();
        while i > 0 {
            i -= 1;
            let w = &self.windows[i];
            if !is_wanted(w.request.id()) {
                self.close(i);
            } else if Role::of(&w.request) != w.role {
                // (its role is read as it opens: opened again below, not ended — the app goes on)
                self.reopen(i);
            }
        }
        // (a request changed — its role — is tried again where it couldn't be opened)
        self.failed.retain(|&(id, role)| wanted.iter().any(|r| r.id() == id && Role::of(r) == role));
        for r in &wanted {
            let id = r.id();
            if !r.visible()
                || self.windows.iter().any(|w| w.request.id() == id)
                || self.failed.iter().any(|f| f.0 == id)
            {
                continue;
            }
            let opened = (self.make)(r).and_then(|platform| {
                let mut core = AppCore::window(platform, self.app.config(), r.clone());
                core.start().then_some(core)
            });
            match opened {
                Some(core) => self.windows.push(Open { request: r.clone(), role: Role::of(r), core }),
                None => {
                    log(&format!("kompoz: the window '{}' couldn't be opened", r.title()));
                    self.failed.push((id, Role::of(r)));
                }
            }
        }
        // (a window a secure one opened is secure with it: the openers come before what they opened)
        let mut secure: Vec<WindowId> = Vec::new();
        let opened = |core: &AppCore<P>| -> Vec<WindowId> {
            let windows = core.host().filter(|_| core.is_secure()).map(|h| h.window_registry().windows());
            windows.unwrap_or_default().iter().map(|r| r.id()).collect()
        };
        secure.extend(opened(&self.app));
        for w in &mut self.windows {
            w.core.set_opener_secure(secure.contains(&w.request.id()));
            secure.extend(opened(&w.core));
        }
        let clock = self.app.virtual_time();
        let real_time = self.app.script_real_time();
        for w in &mut self.windows {
            w.core.set_visible(w.request.visible());
            w.core.sync_window();
            w.core.set_virtual_clock(clock);
            if real_time {
                w.core.set_script_real_time(); // (what the app's script hands on runs in real time too)
            }
        }
        // "@Title: command": to the window of that title (the root's script's, or a window's); an app of windows'
        // own commands (no title) to its first window.
        let mut forwards = self.app.take_script_forwards();
        for w in &mut self.windows {
            forwards.extend(w.core.take_script_forwards());
        }
        // (the root of an app of windows held while its windows still have commands it handed them before to run:
        // where they frame in step with it, never; on a display whose windows frame at their own pace, until they
        // have)
        let behind = self.windows.iter().any(|w| w.core.script_pending());
        for (title, command) in forwards {
            let title = title.trim();
            if title.is_empty() {
                match self.windows.first_mut() {
                    Some(w) => w.core.run_script(&command),
                    None => log(&format!("kompoz: script: '{command}': the app has no window")),
                }
                continue;
            }
            match self.windows.iter_mut().find(|w| w.core.title() == title) {
                Some(w) => w.core.run_script(&command),
                None if self.app.title() == title => self.app.run_script(&command),
                None => log(&format!("kompoz: script: no window titled '{title}'")),
            }
        }
        if self.app.is_application() {
            self.app.hold_script(behind);
        }
        // (the root's `quit` after its windows have run all it handed them, these too: on a display whose windows
        // frame at their own pace, a shot handed on with the quit would otherwise never be taken)
        let running = self.windows.iter().any(|w| w.core.script_running() || w.core.writing());
        self.app.hold_quit(running);
    }

    /// Window `index` closed: its core quit, then gone (its host and device before its platform window).
    fn close(&mut self, index: usize) {
        let mut w = self.windows.remove(index);
        w.core.quit();
        drop(w);
    }

    /// Window `index`'s role changed: its platform window and core released, not quit (the app goes on: no state or
    /// geometry written), the window opened again as its request now says.
    fn reopen(&mut self, index: usize) {
        // (No `save_window_geometry`: the window isn't going, it is made again, and a layer or popup's place is the
        // platform's to choose, not the user's to be kept for the next run.)
        drop(self.windows.remove(index));
    }

    /// Whether the app is done: its root asked (the main window closed, a signal, `exit_application`, a script's
    /// `quit`), a window's script quit, or (`application { }`) nothing is left in it — no window asked for (hidden
    /// ones too: their compositions go on), no host's keep-alive held
    /// ([`WindowRegistry::keeps_alive`](kompoz_ui::window::WindowRegistry::keeps_alive): a tray icon's, the KompozR
    /// library kompoz-tray's), (stage 20) no coroutine of its composition's effects running (a `LaunchedEffect`'s: a
    /// desktop portal's backend serving its requests) — after its first frame (Compose Desktop's application ends
    /// as its last window closes and its effects are done).
    pub fn quitting(&self) -> bool {
        if self.app.quitting() || self.windows.iter().any(|w| w.core.quitting()) {
            return true;
        }
        self.app.is_application()
            && self.app.frames() > 0
            && self.windows.is_empty()
            && self.wanted().iter().all(|r| self.failed.iter().any(|f| f.0 == r.id()))
            && !self.kept_alive()
    }

    /// Before the platform goes: the windows closed, the root's state written
    /// (`KOMPOZ_STATE_FILE`).
    pub fn quit(&mut self) {
        while !self.windows.is_empty() {
            // ((stage 16 T1) each window's place, for hot restart's next build)
            self.windows[self.windows.len() - 1].core.save_window_geometry();
            self.close(self.windows.len() - 1);
        }
        set_application_control(None);
        self.app.quit();
    }
}

impl<P: Platform> Drop for AppWindows<P> {
    fn drop(&mut self) {
        // (The windows before the root: its renderer has the app's bitmaps.)
        while !self.windows.is_empty() {
            let w = self.windows.pop();
            drop(w);
        }
        set_application_control(None);
    }
}

/// A menu's item as the platform shows it: without its callbacks, its icon drawn at 16 px (a window's menu
/// bar's, a tray icon's: the KompozR library kompoz-tray's, through `backend::menu_item`).
pub fn menu_item(item: &MenuItem) -> TrayMenuItem {
    menu_item_sized(item, 16)
}

/// (stage 20) The same, its icon drawn at `icon_size` px (a context menu's: the platform's size at the window's
/// density).
pub fn menu_item_sized(item: &MenuItem, icon_size: i32) -> TrayMenuItem {
    TrayMenuItem {
        kind: item.kind,
        text: item.text.clone(),
        enabled: item.enabled,
        mnemonic: item.mnemonic,
        shortcut: item.shortcut.map(|s| {
            let mut modifiers = KeyModifiers::None;
            for (on, m) in [
                (s.ctrl, KeyModifiers::Ctrl),
                (s.shift, KeyModifiers::Shift),
                (s.alt, KeyModifiers::Alt),
                (s.meta, KeyModifiers::Meta),
            ] {
                if on {
                    modifiers = modifiers | m;
                }
            }
            (modifiers, key_name(s.key))
        }),
        icon: item.icon.as_ref().and_then(|i| paint_image(&**i, icon_size)),
        items: if item.kind == MenuItemKind::Menu {
            item.items.iter().map(|i| menu_item_sized(i, icon_size)).collect()
        } else {
            Vec::new()
        },
        placement: item.placement,
        role: item.role,
    }
}

/// A key's name as the desktop's menus show a shortcut (xkb's keysym names: "q", "F4", "Delete").
pub fn key_name(key: Key) -> String {
    let named = [
        (Key::Enter, "Return"),
        (Key::Escape, "Escape"),
        (Key::Tab, "Tab"),
        (Key::Spacebar, "space"),
        (Key::Backspace, "BackSpace"),
        (Key::Delete, "Delete"),
        (Key::Insert, "Insert"),
        (Key::MoveHome, "Home"),
        (Key::MoveEnd, "End"),
        (Key::PageUp, "Page_Up"),
        (Key::PageDown, "Page_Down"),
        (Key::DirectionUp, "Up"),
        (Key::DirectionDown, "Down"),
        (Key::DirectionLeft, "Left"),
        (Key::DirectionRight, "Right"),
        (Key::Plus, "plus"),
        (Key::Minus, "minus"),
        (Key::Comma, "comma"),
        (Key::Period, "period"),
    ];
    if let Some((_, name)) = named.iter().find(|(k, _)| *k == key) {
        return name.to_string();
    }
    for (i, f) in crate::keys::FUNCTION_KEYS.iter().enumerate() {
        if *f == key {
            return format!("F{}", i + 1);
        }
    }
    match char::from_u32(key.typed_code_point(false) as u32) {
        Some(c) if c != '\0' => c.to_string(),
        _ => String::new(),
    }
}
