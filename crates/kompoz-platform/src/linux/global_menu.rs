//! The windows' menu bars on a Linux desktop with a global menu (KDE's, Unity's: a
//! `com.canonical.AppMenu.Registrar` on the session bus): each window's menus a `com.canonical.dbusmenu` of its own
//! ([`dbusmenu`](super::dbusmenu), at `/WindowMenu/<window>`), an X11 window registered with the registrar by its id
//! (`RegisterWindow`; a Wayland window's surface told the address through KDE's appmenu protocol by its platform); a
//! click told to the platform's loop (a wake) as an [`Event::MenuBarItem`], the registrar coming or going as
//! [`Event::MenuBarHostChanged`] (the windows' menu bars shown again: by the desktop, or drawn in the windows). Our
//! own D-Bus client ([`dbus`](super::dbus)), on a thread of its own.
//!
//! (stage 20 WP4c) The tray icons that shared this thread are the KompozR library kompoz-tray's now, on a connection
//! of their own; the dbusmenu both serve is [`dbusmenu`](super::dbusmenu).

use super::dbus::{Connection, MatchRule, Message, MessageType, Value, errors};
use super::dbusmenu::{self, Item, MENU, flatten};
use super::desktop::Notify;
use super::sys;
use crate::app::{Event, TrayMenuItem};
use kompoz_ui::window::WindowId;
use std::os::fd::{AsFd, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

const REGISTRAR: &str = "com.canonical.AppMenu.Registrar";
const REGISTRAR_PATH: &str = "/com/canonical/AppMenu/Registrar";
/// A window's menu bar's dbusmenu: `/WindowMenu/<window>` (its `WindowId`'s number).
pub const WINDOW_MENU_PREFIX: &str = "/WindowMenu/";
const CALL_TIMEOUT: Duration = Duration::from_secs(2);

/// A window's menu bar as the bus's thread shows it: the window (its id's number), its X11 window (registered with
/// the registrar by it; none: a Wayland window, whose platform tells its compositor), its menus flattened, their
/// revision.
#[derive(Clone, Debug)]
struct WindowMenu {
    window: u64,
    xid: Option<u32>,
    items: Vec<Item>,
    revision: u32,
}

/// What the platform's thread and the bus's share (under the mutex).
#[derive(Default)]
struct State {
    /// The windows' menu bars, and whether they changed since they were last published.
    windows: Vec<WindowMenu>,
    windows_changed: bool,
    /// What the user did since, for the platform's thread.
    actions: Vec<Event>,
}

struct Shared {
    notify: Notify,
    running: AtomicBool,
    /// A global menu's registrar is on the bus (the desktop shows the windows' menu bars).
    registrar: AtomicBool,
    /// The connection's name on the bus (what a Wayland compositor is told a window's menu is at), once connected.
    bus_name: Mutex<Option<String>>,
    state: Mutex<State>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The windows' menu bars on the session bus: its thread, what the platform gives it and takes from it.
pub struct GlobalMenu {
    shared: Arc<Shared>,
    /// What wakes the bus's thread (an eventfd: a menu bar changed, stopping), and the thread.
    thread: Option<(Arc<OwnedFd>, JoinHandle<()>)>,
}

impl GlobalMenu {
    /// Started on the session bus at `address` (none: there is none, the menu bars are drawn in the windows);
    /// `notify` called on its thread as the user does something with a menu, or the registrar comes or goes.
    pub fn new(notify: Notify, address: Option<String>) -> GlobalMenu {
        let shared = Arc::new(Shared {
            notify,
            running: AtomicBool::new(true),
            registrar: AtomicBool::new(false),
            bus_name: Mutex::new(None),
            state: Mutex::new(State::default()),
        });
        let thread = address.and_then(|address| {
            let wake = Arc::new(sys::eventfd().ok()?);
            let (shared, their_wake) = (shared.clone(), wake.clone());
            let thread = std::thread::Builder::new()
                .name("kompoz-global-menu".into())
                .spawn(move || run(&shared, &their_wake, &address))
                .ok()?;
            Some((wake, thread))
        });
        GlobalMenu { shared, thread }
    }

    /// Whether the desktop shows the windows' menu bars (a global menu's registrar on the bus).
    pub fn global_menu(&self) -> bool {
        self.thread.is_some() && self.shared.registrar.load(Ordering::SeqCst)
    }

    /// The connection's name on the bus, once connected (where the windows' menus are).
    pub fn bus_name(&self) -> Option<String> {
        self.shared.bus_name.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Window `window`'s menu bar as it is now (none: gone), its X11 window `xid` (registered with the registrar by
    /// it; none: a Wayland window's, told to the compositor by its platform): published at
    /// [`window_menu_path`]`(window)`.
    pub fn set_window_menu(&self, window: u64, menus: Option<&[TrayMenuItem]>, xid: Option<u32>) {
        {
            let mut state = self.shared.state();
            let at = state.windows.iter().position(|w| w.window == window);
            match (menus, at) {
                (Some(menus), Some(i)) => {
                    let w = &mut state.windows[i];
                    (w.items, w.xid, w.revision) = (flatten(menus), xid, w.revision + 1);
                }
                (Some(menus), None) => {
                    state.windows.push(WindowMenu { window, xid, items: flatten(menus), revision: 1 })
                }
                (None, Some(i)) => {
                    state.windows.remove(i);
                }
                (None, None) => return,
            }
            state.windows_changed = true;
        }
        self.wake();
    }

    /// What the user did since, as events for the app's core.
    pub fn take_actions(&self) -> Vec<Event> {
        std::mem::take(&mut self.shared.state().actions)
    }

    fn wake(&self) {
        if let Some((wake, _)) = &self.thread {
            let _ = sys::eventfd_write(wake.as_fd(), 1);
        }
    }
}

impl Drop for GlobalMenu {
    fn drop(&mut self) {
        self.shared.running.store(false, Ordering::SeqCst);
        self.wake();
        if let Some((_, thread)) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Where window `window`'s menu bar is published (its dbusmenu).
pub fn window_menu_path(window: u64) -> String {
    format!("{WINDOW_MENU_PREFIX}{window}")
}

/// The bus's thread: connected, watching for the registrar; then publishing and answering until stopped.
fn run(shared: &Shared, wake: &OwnedFd, address: &str) {
    let running = || shared.running.load(Ordering::SeqCst);
    let Ok(mut bus) = Connection::open(address) else { return };
    let rule = MatchRule::signal().interface("org.freedesktop.DBus").member("NameOwnerChanged").arg(0, REGISTRAR);
    let _ = bus.add_match(&rule);
    *shared.bus_name.lock().unwrap_or_else(|e| e.into_inner()) = Some(bus.unique_name().to_string());
    if name_there(&mut bus, REGISTRAR) {
        shared.registrar.store(true, Ordering::SeqCst);
        shared.state().actions.push(Event::MenuBarHostChanged); // (the windows' menu bars: the desktop's)
        (shared.notify)();
    }
    // (The windows registered with the registrar: their ids, their X11 windows.)
    let mut registered_windows: Vec<(u64, u32)> = Vec::new();
    while running() {
        if publish_windows(shared, &mut bus, &mut registered_windows).is_err() {
            return;
        }
        match bus.read(None, Some(wake.as_fd())) {
            Ok(Some(m)) if m.kind == MessageType::MethodCall => {
                if handle(shared, &mut bus, &m).is_err() {
                    return;
                }
            }
            Ok(Some(m)) if m.is_signal("org.freedesktop.DBus", "NameOwnerChanged") => {
                // (A global menu came or went: the windows registered with the new one, or drawn again.)
                registered_windows.clear();
                let there = name_there(&mut bus, REGISTRAR);
                if shared.registrar.swap(there, Ordering::SeqCst) != there {
                    let mut state = shared.state();
                    state.windows_changed = true;
                    state.actions.push(Event::MenuBarHostChanged);
                }
                (shared.notify)();
            }
            Ok(_) => {}
            Err(_) => return, // (the bus went away)
        }
    }
}

/// Whether `name` has an owner on the bus (a global menu's registrar).
fn name_there(bus: &mut Connection, name: &str) -> bool {
    let reply = bus.call_method(
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        vec![Value::str(name)],
        CALL_TIMEOUT,
    );
    reply.ok().and_then(|r| r.first().and_then(Value::as_bool)).unwrap_or(false)
}

/// What changed in the windows' menu bars since: X11 windows registered with the registrar (`RegisterWindow`) as
/// they come, `UnregisterWindow` as they go; those that stay told to read their menus again (`LayoutUpdated`).
fn publish_windows(
    shared: &Shared,
    bus: &mut Connection,
    registered: &mut Vec<(u64, u32)>,
) -> Result<(), super::dbus::Error> {
    let windows = {
        let mut state = shared.state();
        if !state.windows_changed {
            return Ok(());
        }
        state.windows_changed = false;
        state.windows.clone()
    };
    let there = shared.registrar.load(Ordering::SeqCst);
    let gone: Vec<(u64, u32)> = registered
        .iter()
        .filter(|(w, xid)| !windows.iter().any(|m| m.window == *w && m.xid == Some(*xid)))
        .copied()
        .collect();
    for (_, xid) in &gone {
        if there {
            let call = Message::method_call(Some(REGISTRAR), REGISTRAR_PATH, Some(REGISTRAR), "UnregisterWindow")
                .with_body(vec![Value::Uint32(*xid)]);
            bus.send(&call)?;
        }
    }
    registered.retain(|r| !gone.contains(r));
    for w in &windows {
        let path = window_menu_path(w.window);
        match w.xid {
            Some(xid) if there && !registered.contains(&(w.window, xid)) => {
                let call = Message::method_call(Some(REGISTRAR), REGISTRAR_PATH, Some(REGISTRAR), "RegisterWindow")
                    .with_body(vec![Value::Uint32(xid), Value::path(path.as_str())]);
                if bus.call(call, CALL_TIMEOUT).is_ok() {
                    registered.push((w.window, xid));
                }
            }
            _ => {
                let layout = Message::signal(&path, MENU, "LayoutUpdated")
                    .with_body(vec![Value::Uint32(w.revision), Value::Int32(0)]);
                bus.send(&layout)?;
            }
        }
    }
    Ok(())
}

/// A call answered (under the mutex: the menu bars as last set), the actions it took notified.
fn handle(shared: &Shared, bus: &mut Connection, call: &Message) -> Result<(), super::dbus::Error> {
    if bus.answer_peer(call)? {
        return Ok(());
    }
    let path = call.path.as_deref().unwrap_or("");
    let interface = call.interface.as_deref().unwrap_or("");
    let member = call.member.as_deref().unwrap_or("");
    let (reply, acted) = {
        let mut state = shared.state();
        let before = state.actions.len();
        let reply = answer(&mut state, path, interface, member, call);
        (reply, state.actions.len() > before)
    };
    if acted {
        (shared.notify)(); // (the platform's loop woken)
    }
    match reply {
        Ok(Some(body)) => bus.reply(call, body),
        Ok(None) => Ok(()),
        Err((name, text)) => bus.reply_error(call, name, text),
    }
}

fn answer(state: &mut State, path: &str, interface: &str, member: &str, call: &Message) -> dbusmenu::Answer {
    let Some(window) = path.strip_prefix(WINDOW_MENU_PREFIX).and_then(|id| id.parse::<u64>().ok()) else {
        return Err((errors::UNKNOWN_OBJECT, "No such object"));
    };
    let Some(menu) = state.windows.iter().find(|w| w.window == window).cloned() else {
        return Err((errors::UNKNOWN_OBJECT, "No such object"));
    };
    let mut clicked = |path: Vec<usize>| state.actions.push(Event::MenuBarItem { window: WindowId(window), path });
    dbusmenu::answer(&menu.items, menu.revision, interface, member, call, &mut clicked)
}
