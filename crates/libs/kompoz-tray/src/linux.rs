//! The app's tray icons and their notifications on a Linux desktop: each tray icon a StatusNotifierItem on the
//! session bus (`org.kde.StatusNotifierItem`, registered with `org.kde.StatusNotifierWatcher`: KDE's tray, GNOME's
//! AppIndicator extension, waybar's, …), its menu a `com.canonical.dbusmenu` (the core platform's:
//! `kompoz_platform::backend::linux::dbusmenu`, which the windows' menu bars on a global menu are too); the desktop's
//! notifications through `org.freedesktop.Notifications`' `Notify` (KDE's, GNOME's, mako, dunst: there with no tray
//! too). KompozR's own D-Bus client (kompoz-platform-sys's), on a connection and a thread of their own; what the user
//! does with them (an icon activated, a menu item clicked) told as [`TrayEvent`]s ([`crate::deliver`]: the Tray's
//! callbacks run on the UI thread). An activation's x and y (where the host has the icon: KDE's) go with its action,
//! a tray icon's panel's anchor (none where the host sends (0, 0), as hosts that don't know do).
//!
//! A notification is sent with the server's "default" action (what a click on it invokes, its `ActionInvoked`), so
//! that a click on it is its tray icon's `on_action`, as Compose Desktop's AWT TrayIcon has a click on its message
//! (and as macOS's and Windows' backends do); the server's ids for the notifications kept until they close
//! (`NotificationClosed`).
//!
//! A tray started (or restarted) after the app has its icons registered with it again (the watcher's
//! `NameOwnerChanged`).

use crate::{TrayBackend, TrayEvent, TrayIcon};
use kompoz_graphics::IntOffset;
use kompoz_notifications::{Notification, NotificationType};
use kompoz_platform::app::TrayImage;
use kompoz_platform::backend::linux::dbusmenu::{self, INTROSPECTABLE, Item, MENU, PROPERTIES, flatten};
use kompoz_platform_sys::linux::dbus::{self, Connection, MatchRule, Message, MessageType, Type, Value, errors};
use kompoz_platform_sys::linux::sys;
use std::os::fd::{AsFd, OwnedFd};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

const ITEM: &str = "org.kde.StatusNotifierItem";
const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS_PATH: &str = "/org/freedesktop/Notifications";
const ITEM_PREFIX: &str = "/StatusNotifierItem/";
const MENU_PREFIX: &str = "/MenuBar/";
const CALL_TIMEOUT: Duration = Duration::from_secs(2);

/// One icon as the bus's thread shows it: what it had at the last sync, its menu flattened, the menu's revision.
#[derive(Clone, Debug)]
struct Icon {
    icon: TrayIcon,
    /// Its pictures as the spec has them: ARGB32 in network byte order.
    pixmaps: Vec<(i32, i32, Vec<u8>)>,
    items: Vec<Item>,
    revision: u32,
}

/// A notification to send, as the bus's thread sends it.
struct Sent {
    app: String,
    /// The tray icon it is sent through (whose `on_action` a click on it is).
    tray: u64,
    notification: Notification,
    /// Its icon (the tray icon's, the largest; for one without a type), RGBA.
    image: Option<(i32, i32, Vec<u8>)>,
}

/// What the platform's thread and the bus's share (under the mutex).
#[derive(Default)]
struct State {
    icons: Vec<Icon>,
    /// Icons to register again, or tell to read theirs again.
    changed: bool,
    notifications: Vec<Sent>,
    /// What the user did since, to be told.
    actions: Vec<TrayEvent>,
}

struct Shared {
    app: String,
    /// Told what the user did (on the bus's thread).
    on_event: Arc<dyn Fn(TrayEvent) + Send + Sync>,
    running: AtomicBool,
    /// A StatusNotifierWatcher is on the bus (a tray shows the icons).
    watcher: AtomicBool,
    state: Mutex<State>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// What the user did since, told (outside the mutex).
    fn tell(&self) {
        let actions = std::mem::take(&mut self.state().actions);
        for a in actions {
            (self.on_event)(a);
        }
    }
}

/// The app's tray icons and notifications on the session bus: its thread, what the app gives it.
pub struct StatusNotifier {
    shared: Arc<Shared>,
    /// What wakes the bus's thread (an eventfd: icons synced, a notification, stopping), and the thread.
    thread: Option<(Arc<OwnedFd>, JoinHandle<()>)>,
}

impl StatusNotifier {
    /// Started for the app named `app`, on the session bus at `address` (none: there is none, nothing is shown);
    /// `on_event` called on its thread as the user does something with an icon.
    pub fn new(app: &str, address: Option<String>, on_event: Arc<dyn Fn(TrayEvent) + Send + Sync>) -> StatusNotifier {
        let shared = Arc::new(Shared {
            app: app.to_string(),
            on_event,
            running: AtomicBool::new(true),
            watcher: AtomicBool::new(false),
            state: Mutex::new(State::default()),
        });
        let thread = address.and_then(|address| {
            let wake = Arc::new(sys::eventfd().ok()?);
            let (shared, their_wake) = (shared.clone(), wake.clone());
            let thread = std::thread::Builder::new()
                .name("kompoz-tray".into())
                .spawn(move || run(&shared, &their_wake, &address))
                .ok()?;
            Some((wake, thread))
        });
        StatusNotifier { shared, thread }
    }

    /// Whether a tray shows the icons: the bus there and a StatusNotifierWatcher on it.
    pub fn available(&self) -> bool {
        self.thread.is_some() && self.shared.watcher.load(Ordering::SeqCst)
    }

    /// The icons as the app asks for them now (the platform's thread): new ones registered, gone ones gone, the
    /// others told to read theirs again.
    pub fn sync(&self, trays: &[TrayIcon]) {
        {
            let mut state = self.shared.state();
            let icons = trays
                .iter()
                .map(|t| {
                    let revision = state.icons.iter().find(|i| i.icon.id == t.id).map_or(1, |i| i.revision + 1);
                    Icon {
                        icon: t.clone(),
                        pixmaps: t.images.iter().map(argb).collect(),
                        items: flatten(&t.menu),
                        revision,
                    }
                })
                .collect();
            state.icons = icons;
            state.changed = true;
        }
        self.wake();
    }

    /// A notification of the desktop's sent by the app for its icon `tray` (shown with the icon's picture when it
    /// has no type).
    pub fn notify(&self, tray: &TrayIcon, notification: &Notification) {
        let image = (notification.r#type == NotificationType::None)
            .then(|| tray.images.iter().max_by_key(|i| i.width))
            .flatten()
            .map(|i| (i.width, i.height, i.rgba.clone()));
        self.shared.state().notifications.push(Sent {
            app: self.shared.app.clone(),
            tray: tray.id,
            notification: notification.clone(),
            image,
        });
        self.wake();
    }

    fn wake(&self) {
        if let Some((wake, _)) = &self.thread {
            let _ = sys::eventfd_write(wake.as_fd(), 1);
        }
    }
}

impl Drop for StatusNotifier {
    fn drop(&mut self) {
        self.shared.running.store(false, Ordering::SeqCst);
        self.wake();
        if let Some((_, thread)) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A picture as the StatusNotifierItem spec has it: ARGB32, network byte order.
fn argb(image: &TrayImage) -> (i32, i32, Vec<u8>) {
    let mut out = Vec::with_capacity(image.rgba.len());
    for p in image.rgba.as_chunks::<4>().0 {
        out.extend_from_slice(&[p[3], p[0], p[1], p[2]]);
    }
    (image.width, image.height, out)
}

fn item_path(id: u64) -> String {
    format!("{ITEM_PREFIX}{id}")
}

fn menu_path(id: u64) -> String {
    format!("{MENU_PREFIX}{id}")
}

/// The bus's thread: connected, watching for the watcher; then publishing, sending and answering until stopped.
fn run(shared: &Shared, wake: &OwnedFd, address: &str) {
    let running = || shared.running.load(Ordering::SeqCst);
    let Ok(mut bus) = Connection::open(address) else { return };
    let rule = MatchRule::signal().interface("org.freedesktop.DBus").member("NameOwnerChanged").arg(0, WATCHER);
    let _ = bus.add_match(&rule);
    for member in ["ActionInvoked", "NotificationClosed"] {
        let _ = bus.add_match(&MatchRule::signal().interface(NOTIFICATIONS).member(member));
    }
    shared.watcher.store(name_there(&mut bus, WATCHER), Ordering::SeqCst);
    let mut registered: Vec<u64> = Vec::new();
    let mut notifications = Notifications::default();
    while running() {
        if publish(shared, &mut bus, &mut registered).is_err()
            || send_notifications(shared, &mut bus, &mut notifications).is_err()
        {
            return;
        }
        match bus.read(None, Some(wake.as_fd())) {
            Ok(Some(m)) if m.kind == MessageType::MethodCall => {
                if handle(shared, &mut bus, &m).is_err() {
                    return;
                }
            }
            Ok(Some(m)) if matches!(m.kind, MessageType::MethodReturn | MessageType::Error) => {
                notifications.replied(&m)
            }
            Ok(Some(m))
                if m.is_signal(NOTIFICATIONS, "ActionInvoked") || m.is_signal(NOTIFICATIONS, "NotificationClosed") =>
            {
                let id = m.arg(0).and_then(Value::as_u32).unwrap_or(0);
                if m.is_signal(NOTIFICATIONS, "NotificationClosed") {
                    notifications.closed(id);
                } else if let Some(tray) = notifications.clicked(id, m.arg(1).and_then(Value::as_str).unwrap_or("")) {
                    (shared.on_event)(TrayEvent::Action { tray, at: None });
                }
            }
            Ok(Some(m)) if m.is_signal("org.freedesktop.DBus", "NameOwnerChanged") => {
                // (A tray came or went: the icons registered with the new one.)
                registered.clear();
                shared.watcher.store(name_there(&mut bus, WATCHER), Ordering::SeqCst);
                shared.state().changed = true;
            }
            Ok(_) => {}
            Err(_) => return, // (the bus went away)
        }
    }
}

/// Whether `name` has an owner on the bus (the tray's watcher).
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

/// What changed since: new icons registered with the watcher (by path, on this connection), the others told to
/// read their pictures, tooltips and menus again.
fn publish(shared: &Shared, bus: &mut Connection, registered: &mut Vec<u64>) -> Result<(), dbus::Error> {
    let icons = {
        let mut state = shared.state();
        if !state.changed {
            return Ok(());
        }
        state.changed = false;
        state.icons.clone()
    };
    let there = shared.watcher.load(Ordering::SeqCst);
    registered.retain(|id| icons.iter().any(|i| i.icon.id == *id));
    for icon in &icons {
        let id = icon.icon.id;
        if !registered.contains(&id) {
            if there {
                let call =
                    Message::method_call(Some(WATCHER), WATCHER_PATH, Some(WATCHER), "RegisterStatusNotifierItem")
                        .with_body(vec![Value::str(item_path(id))]);
                if bus.call(call, CALL_TIMEOUT).is_ok() {
                    registered.push(id);
                }
            }
            continue;
        }
        for member in ["NewIcon", "NewToolTip", "NewTitle"] {
            bus.send(&Message::signal(&item_path(id), ITEM, member))?;
        }
        let layout = Message::signal(&menu_path(id), MENU, "LayoutUpdated")
            .with_body(vec![Value::Uint32(icon.revision), Value::Int32(0)]);
        bus.send(&layout)?;
    }
    Ok(())
}

/// The notifications the bus's thread sent, by the server's ids: whose tray icon each is (a click on it that icon's
/// `on_action`).
#[derive(Default)]
struct Notifications {
    /// `Notify` calls not answered yet: their serials, their tray icons.
    asked: Vec<(u32, u64)>,
    /// Notifications shown: the server's ids, their tray icons.
    shown: Vec<(u32, u64)>,
}

impl Notifications {
    /// A reply that may be a `Notify`'s: its notification's id kept with its tray icon (an error's: forgotten).
    fn replied(&mut self, reply: &Message) {
        let Some(at) = self.asked.iter().position(|(serial, _)| reply.reply_serial == Some(*serial)) else { return };
        let (_, tray) = self.asked.remove(at);
        if reply.kind == MessageType::MethodReturn
            && let Some(id) = reply.body.first().and_then(Value::as_u32)
        {
            self.shown.push((id, tray));
        }
    }

    /// `ActionInvoked(id, key)`: the tray icon whose `on_action` it is (its "default" action: a click on the
    /// notification); none for another app's notification, or another action.
    fn clicked(&self, id: u32, key: &str) -> Option<u64> {
        (key == "default").then(|| self.shown.iter().find(|(i, _)| *i == id).map(|(_, tray)| *tray)).flatten()
    }

    /// `NotificationClosed(id, reason)`: forgotten (the server may give its id to another).
    fn closed(&mut self, id: u32) {
        self.shown.retain(|(i, _)| *i != id);
    }
}

/// The notifications sent since: `Notify(app_name, replaces_id, app_icon, summary, body, actions, hints,
/// expire_timeout)`, a type's icon by its freedesktop name, else the tray icon's picture (the `image-data` hint,
/// `(iiibiiay)`), the "default" action (a click), the server's own timeout; their replies (the ids) read as they come.
fn send_notifications(
    shared: &Shared,
    bus: &mut Connection,
    notifications: &mut Notifications,
) -> Result<(), dbus::Error> {
    let sent = std::mem::take(&mut shared.state().notifications);
    for n in sent {
        let serial = bus.send(&notify_message(&n))?;
        notifications.asked.push((serial, n.tray));
    }
    Ok(())
}

fn notify_message(n: &Sent) -> Message {
    let icon = match n.notification.r#type {
        NotificationType::Info => "dialog-information",
        NotificationType::Warning => "dialog-warning",
        NotificationType::Error => "dialog-error",
        NotificationType::None => "",
    };
    let mut hints = Vec::new();
    if let Some((w, h, rgba)) = &n.image
        && icon.is_empty()
    {
        let data = Value::Struct(vec![
            Value::Int32(*w),
            Value::Int32(*h),
            Value::Int32(w * 4),
            Value::Boolean(true),
            Value::Int32(8),
            Value::Int32(4),
            Value::Array(Type::Byte, rgba.iter().map(|&b| Value::Byte(b)).collect()),
        ]);
        hints.push((Value::str("image-data"), Value::variant(data)));
    }
    let urgency = match n.notification.r#type {
        NotificationType::Error => 2u8,
        _ => 1,
    };
    hints.push((Value::str("urgency"), Value::variant(Value::Byte(urgency))));
    Message::method_call(Some(NOTIFICATIONS), NOTIFICATIONS_PATH, Some(NOTIFICATIONS), "Notify").with_body(vec![
        Value::str(n.app.as_str()),
        Value::Uint32(0),
        Value::str(icon),
        Value::str(n.notification.title.as_str()),
        Value::str(n.notification.message.as_str()),
        // (The "default" action: what a click on the notification invokes; servers don't show it as a button.)
        Value::array(Type::String, vec![Value::str("default"), Value::str("")]),
        Value::dict(Type::String, Type::Variant, hints),
        Value::Int32(-1),
    ])
}

/// A StatusNotifierItem's property.
fn item_property(app: &str, icon: &Icon, name: &str) -> Option<Value> {
    let s = |v: &str| Some(Value::variant(Value::str(v)));
    let pixmaps = |list: &[(i32, i32, Vec<u8>)]| {
        let items = list
            .iter()
            .map(|(w, h, argb)| {
                Value::Struct(vec![
                    Value::Int32(*w),
                    Value::Int32(*h),
                    Value::Array(Type::Byte, argb.iter().map(|&b| Value::Byte(b)).collect()),
                ])
            })
            .collect();
        Value::array(Type::Struct(vec![Type::Int32, Type::Int32, Type::Array(Box::new(Type::Byte))]), items)
    };
    match name {
        "Category" => s("ApplicationStatus"),
        "Id" => s(&format!("{app}-{}-{}", std::process::id(), icon.icon.id)),
        "Title" => s(if icon.icon.tooltip.is_empty() { app } else { &icon.icon.tooltip }),
        "Status" => s("Active"),
        "IconName" | "OverlayIconName" | "AttentionIconName" | "IconThemePath" => s(""),
        "WindowId" => Some(Value::variant(Value::Int32(0))),
        "ItemIsMenu" => Some(Value::variant(Value::Boolean(false))),
        "Menu" => Some(Value::variant(Value::path(menu_path(icon.icon.id)))),
        "IconPixmap" => Some(Value::variant(pixmaps(&icon.pixmaps))),
        "OverlayIconPixmap" | "AttentionIconPixmap" => Some(Value::variant(pixmaps(&[]))),
        "ToolTip" => Some(Value::variant(Value::Struct(vec![
            Value::str(""),
            pixmaps(&[]),
            Value::str(icon.icon.tooltip.as_str()),
            Value::str(""),
        ]))),
        _ => None,
    }
}

const ITEM_PROPERTIES: [&str; 15] = [
    "Category",
    "Id",
    "Title",
    "Status",
    "WindowId",
    "IconName",
    "IconPixmap",
    "OverlayIconName",
    "OverlayIconPixmap",
    "AttentionIconName",
    "AttentionIconPixmap",
    "ToolTip",
    "ItemIsMenu",
    "Menu",
    "IconThemePath",
];

/// A call answered (under the mutex: the icons as last synced), the actions it took told.
fn handle(shared: &Shared, bus: &mut Connection, call: &Message) -> Result<(), dbus::Error> {
    if bus.answer_peer(call)? {
        return Ok(());
    }
    let path = call.path.as_deref().unwrap_or("");
    let interface = call.interface.as_deref().unwrap_or("");
    let member = call.member.as_deref().unwrap_or("");
    let (reply, acted) = {
        let mut state = shared.state();
        let before = state.actions.len();
        let reply = answer(shared, &mut state, path, interface, member, call);
        (reply, state.actions.len() > before)
    };
    if acted {
        shared.tell();
    }
    match reply {
        Ok(Some(body)) => bus.reply(call, body),
        Ok(None) => Ok(()),
        Err((name, text)) => bus.reply_error(call, name, text),
    }
}

fn answer(
    shared: &Shared,
    state: &mut State,
    path: &str,
    interface: &str,
    member: &str,
    call: &Message,
) -> dbusmenu::Answer {
    let by = |prefix: &str| path.strip_prefix(prefix).and_then(|id| id.parse::<u64>().ok());
    let (item, menu) = (by(ITEM_PREFIX), by(MENU_PREFIX));
    let Some(icon) = item.or(menu).and_then(|id| state.icons.iter().find(|i| i.icon.id == id)).cloned() else {
        return Err((errors::UNKNOWN_OBJECT, "No such object"));
    };
    let arg_str = |i: usize| call.arg(i).and_then(Value::as_str).unwrap_or("");
    if interface == INTROSPECTABLE && member == "Introspect" && item.is_some() {
        return Ok(Some(vec![Value::str(ITEM_XML)]));
    }
    if interface == PROPERTIES && item.is_some() {
        let (of, name) = (arg_str(0), arg_str(1));
        if member == "Set" {
            return Err((errors::PROPERTY_READ_ONLY, "Read only"));
        }
        let all: Vec<(String, Value)> = if of == ITEM {
            ITEM_PROPERTIES
                .iter()
                .filter_map(|p| Some((p.to_string(), item_property(&shared.app, &icon, p)?)))
                .collect()
        } else {
            Vec::new()
        };
        return match member {
            "Get" => match all.into_iter().find(|(n, _)| n == name) {
                Some((_, v)) => Ok(Some(vec![v])),
                None => Err((errors::UNKNOWN_PROPERTY, "No such property")),
            },
            "GetAll" => {
                let entries = all.into_iter().map(|(n, v)| (Value::String(n), v)).collect();
                Ok(Some(vec![Value::dict(Type::String, Type::Variant, entries)]))
            }
            _ => Err((errors::UNKNOWN_METHOD, "No such method")),
        };
    }
    if item.is_some() && interface == ITEM {
        // Activate (a click), SecondaryActivate (a middle click): the icon's on_action. ContextMenu (the host shows
        // the menu itself from Menu) and Scroll do nothing. Its x, y: where the host has the icon (KDE's), a popup's
        // anchor; (0, 0) where it doesn't know, as such hosts send.
        if member == "Activate" || member == "SecondaryActivate" {
            let x = call.arg(0).and_then(Value::as_i32).unwrap_or(0);
            let y = call.arg(1).and_then(Value::as_i32).unwrap_or(0);
            let at = (x != 0 || y != 0).then_some(IntOffset { x, y });
            state.actions.push(TrayEvent::Action { tray: icon.icon.id, at });
        }
        return Ok(Some(Vec::new()));
    }
    if menu.is_some() {
        let tray = icon.icon.id;
        let mut clicked = |path: Vec<usize>| state.actions.push(TrayEvent::MenuItem { tray, path });
        return dbusmenu::answer(&icon.items, icon.revision, interface, member, call, &mut clicked);
    }
    Err((errors::UNKNOWN_METHOD, "No such method"))
}

const ITEM_XML: &str = r#"<node><interface name="org.kde.StatusNotifierItem">
<property name="Category" type="s" access="read"/><property name="Id" type="s" access="read"/>
<property name="Title" type="s" access="read"/><property name="Status" type="s" access="read"/>
<property name="WindowId" type="i" access="read"/><property name="IconName" type="s" access="read"/>
<property name="IconPixmap" type="a(iiay)" access="read"/><property name="OverlayIconName" type="s" access="read"/>
<property name="OverlayIconPixmap" type="a(iiay)" access="read"/><property name="AttentionIconName" type="s" access="read"/>
<property name="AttentionIconPixmap" type="a(iiay)" access="read"/><property name="ToolTip" type="(sa(iiay)ss)" access="read"/>
<property name="ItemIsMenu" type="b" access="read"/><property name="Menu" type="o" access="read"/>
<property name="IconThemePath" type="s" access="read"/>
<method name="ContextMenu"><arg name="x" type="i" direction="in"/><arg name="y" type="i" direction="in"/></method>
<method name="Activate"><arg name="x" type="i" direction="in"/><arg name="y" type="i" direction="in"/></method>
<method name="SecondaryActivate"><arg name="x" type="i" direction="in"/><arg name="y" type="i" direction="in"/></method>
<method name="Scroll"><arg name="delta" type="i" direction="in"/><arg name="orientation" type="s" direction="in"/></method>
<signal name="NewTitle"/><signal name="NewIcon"/><signal name="NewAttentionIcon"/><signal name="NewOverlayIcon"/>
<signal name="NewToolTip"/><signal name="NewStatus"><arg name="status" type="s"/></signal>
</interface></node>"#;

/// The platform's backend: the app's tray icons on the session bus (none without one).
pub(crate) fn backend() -> Option<Rc<dyn TrayBackend>> {
    let address = dbus::session_bus_address()?;
    let app = kompoz_platform_sys::system::app_name();
    Some(Rc::new(StatusNotifier::new(&app, Some(address), Arc::new(crate::deliver))))
}

impl TrayBackend for StatusNotifier {
    fn supported(&self) -> bool {
        self.available()
    }
    fn sync(&self, trays: &[TrayIcon]) {
        StatusNotifier::sync(self, trays);
    }
    fn notify(&self, tray: &TrayIcon, notification: &Notification) {
        StatusNotifier::notify(self, tray, notification);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_argb_in_network_order() {
        let image = TrayImage { width: 1, height: 1, rgba: vec![10, 20, 30, 40] };
        assert_eq!(argb(&image), (1, 1, vec![40, 10, 20, 30]));
    }
}
