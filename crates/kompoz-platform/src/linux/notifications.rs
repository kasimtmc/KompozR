//! (stage 19) The app's own notifications on a Linux desktop (kompoz-ui's `PlatformNotifications`), on the session bus
//! through our own D-Bus client, on a thread of their own: the desktop's notification server
//! (`org.freedesktop.Notifications`: KDE's, GNOME's, mako, dunst), or inside Flatpak the desktop portal's
//! (`org.freedesktop.portal.Notification`), which the sandbox lets the app reach.
//!
//! The server's: each notification `Notify`'d, an update in place of the one shown under the same id of the app's (its
//! server's id as `replaces_id`, without a sound: `suppress-sound`), its buttons the server's actions (with the
//! "default" one: the notification itself clicked), `CloseNotification` to take it away; `ActionInvoked` told to the
//! app as a `NotificationActionEvent` of the app's id, `NotificationClosed` forgetting the server's id. A progress bar
//! is the `value` hint (0 to 100), which dunst and SwayNC draw as a bar; the others' text says it too (`40%` under it).
//! An ongoing notification stays until it is taken away (`resident`, no timeout). The app's channels give its
//! notifications their urgency (Low and Min: low, a sound suppressed).
//!
//! The portal's (inside Flatpak: `FLATPAK_ID`, `/.flatpak-info`): `AddNotification` under `kompoz-<id>` (added again:
//! replaced), its buttons and default action the portal's, `RemoveNotification`, `ActionInvoked`; no progress bar
//! there (the text says it).

use super::dbus::{Connection, MatchRule, Message, MessageType, Type, Value};
use crate::system::log;
use kompoz_ui::notifications::{
    FOREGROUND_JOB_CANCEL_ACTION, NotificationActionEvent, NotificationChannel, NotificationImportance,
    PlatformNotifications,
};
use kompoz_ui::window::{Notification, NotificationType};
use std::collections::HashMap;
use std::os::fd::{AsFd, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::JoinHandle;
use std::time::Duration;

const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS_PATH: &str = "/org/freedesktop/Notifications";
const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const PORTAL_NOTIFICATION: &str = "org.freedesktop.portal.Notification";
/// How long the server may take to answer a `Notify` (its id is needed for the next update).
const TIMEOUT: Duration = Duration::from_secs(5);
/// The servers that draw the `value` hint as a progress bar (`GetServerInformation`'s name): the others' text says it.
const DRAWS_VALUE: &[&str] = &["dunst", "SwayNotificationCenter", "swaync"];

/// Where the notifications go.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    /// The desktop's notification server.
    Server,
    /// The desktop portal's (inside Flatpak).
    Portal,
}

/// What the app asked, for the bus's thread.
enum Op {
    Show(i32, Notification),
    Close(i32),
}

struct Shared {
    app: String,
    app_id: String,
    way: Way,
    running: AtomicBool,
    ops: Mutex<Vec<Op>>,
    /// The channels' importance, by id.
    channels: Mutex<HashMap<String, NotificationImportance>>,
    on_action: Arc<dyn Fn(NotificationActionEvent) + Send + Sync>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The app's notifications on the session bus: its thread, what the app gives it.
pub struct DesktopNotifications {
    shared: Arc<Shared>,
    /// What wakes the bus's thread (an eventfd: something to send, stopping), and the thread; none: no bus.
    thread: Mutex<Option<(Arc<OwnedFd>, JoinHandle<()>)>>,
}

/// Whether the app runs inside Flatpak's sandbox (where the portal is its way).
pub fn in_flatpak() -> bool {
    std::env::var_os("FLATPAK_ID").is_some_and(|v| !v.is_empty()) || std::path::Path::new("/.flatpak-info").exists()
}

/// The process's, on the session bus (the portal's inside Flatpak), its actions told to the app.
pub fn notifications() -> Option<Arc<dyn PlatformNotifications>> {
    static ONE: OnceLock<Option<Arc<DesktopNotifications>>> = OnceLock::new();
    let one = ONE.get_or_init(|| {
        let address = super::dbus::session_bus_address()?;
        let way = if in_flatpak() { Way::Portal } else { Way::Server };
        let deliver = Arc::new(kompoz_ui::notifications::deliver_notification_action);
        Some(Arc::new(DesktopNotifications::new(
            &address,
            &crate::system::app_name(),
            &crate::system::app_id(),
            way,
            deliver,
        )))
    });
    one.clone().map(|n| n as Arc<dyn PlatformNotifications>)
}

impl DesktopNotifications {
    /// Started for the app named `app` (its id `app_id`: the desktop entry's name), on the bus at `address`, `way`;
    /// `on_action` called on the bus's thread as the user does something with one.
    pub fn new(
        address: &str,
        app: &str,
        app_id: &str,
        way: Way,
        on_action: Arc<dyn Fn(NotificationActionEvent) + Send + Sync>,
    ) -> DesktopNotifications {
        let shared = Arc::new(Shared {
            app: app.to_string(),
            app_id: app_id.to_string(),
            way,
            running: AtomicBool::new(true),
            ops: Mutex::new(Vec::new()),
            channels: Mutex::new(HashMap::new()),
            on_action,
        });
        let thread = (|| {
            let wake = Arc::new(super::sys::eventfd().ok()?);
            let (s, w, address) = (shared.clone(), wake.clone(), address.to_string());
            let thread = std::thread::Builder::new()
                .name("kompoz-notifications".into())
                .spawn(move || run(&s, &w, &address))
                .ok()?;
            Some((wake, thread))
        })();
        DesktopNotifications { shared, thread: Mutex::new(thread) }
    }

    fn push(&self, op: Op) {
        lock(&self.shared.ops).push(op);
        if let Some((wake, _)) = &*lock(&self.thread) {
            let _ = super::sys::eventfd_write(wake.as_fd(), 1);
        }
    }

    /// Stopped (what was asked before sent first), its thread joined.
    pub fn stop(&self) {
        self.shared.running.store(false, Ordering::SeqCst);
        if let Some((wake, thread)) = lock(&self.thread).take() {
            let _ = super::sys::eventfd_write(wake.as_fd(), 1);
            let _ = thread.join();
        }
    }
}

impl Drop for DesktopNotifications {
    fn drop(&mut self) {
        self.stop();
    }
}

impl PlatformNotifications for DesktopNotifications {
    fn notify(&self, id: i32, notification: &Notification) {
        self.push(Op::Show(id, notification.clone()));
    }
    fn cancel(&self, id: i32) {
        self.push(Op::Close(id));
    }
    fn create_channel(&self, channel: &NotificationChannel) {
        lock(&self.shared.channels).insert(channel.id.clone(), channel.importance);
    }
}

/// What the server says of itself.
#[derive(Clone, Default, Debug)]
pub struct Server {
    pub name: String,
    pub actions: bool,
}

/// The bus's thread: connected, the signals watched; then sending what the app asks and telling what the user does,
/// until stopped.
fn run(shared: &Shared, wake: &OwnedFd, address: &str) {
    let Ok(mut bus) = Connection::open(address) else {
        log("kompoz: notifications: no session bus");
        return;
    };
    let server = match shared.way {
        Way::Server => {
            for member in ["ActionInvoked", "NotificationClosed"] {
                let _ = bus.add_match(&MatchRule::signal().interface(NOTIFICATIONS).member(member));
            }
            server_info(&mut bus)
        }
        Way::Portal => {
            let _ = bus.add_match(&MatchRule::signal().interface(PORTAL_NOTIFICATION).member("ActionInvoked"));
            Server { name: "portal".into(), actions: true }
        }
    };
    // (the app's ids and the server's)
    let mut ids: Vec<(i32, u32)> = Vec::new();
    loop {
        let ops = std::mem::take(&mut *lock(&shared.ops));
        for op in ops {
            if send(shared, &server, &mut bus, &mut ids, op).is_err() {
                log("kompoz: notifications: the session bus went away");
                return;
            }
        }
        if !shared.running.load(Ordering::SeqCst) {
            return;
        }
        match bus.read(None, Some(wake.as_fd())) {
            Ok(Some(m)) if m.kind == MessageType::Signal => {
                if let Some(event) = heard(shared.way, &m, &mut ids) {
                    (shared.on_action)(event);
                }
            }
            Ok(_) => {}
            Err(_) => return,
        }
    }
}

/// `GetServerInformation`'s name and whether `GetCapabilities` has buttons.
fn server_info(bus: &mut Connection) -> Server {
    let call = |bus: &mut Connection, member: &str| {
        bus.call_method(NOTIFICATIONS, NOTIFICATIONS_PATH, NOTIFICATIONS, member, vec![], TIMEOUT).unwrap_or_default()
    };
    let name = call(bus, "GetServerInformation").first().and_then(Value::as_str).unwrap_or("").to_string();
    let caps = call(bus, "GetCapabilities");
    let actions = caps.first().and_then(Value::items).is_some_and(|c| c.iter().any(|v| v.as_str() == Some("actions")));
    Server { name, actions }
}

/// An app's id under the portal.
fn portal_id(id: i32) -> String {
    format!("kompoz-{id}")
}

/// What the user did, as a signal says it (the server's ids made the app's); a closed one's ids forgotten.
fn heard(way: Way, m: &Message, ids: &mut Vec<(i32, u32)>) -> Option<NotificationActionEvent> {
    let action = |key: &str| if key == "default" { String::new() } else { key.to_string() };
    match way {
        Way::Server if m.is_signal(NOTIFICATIONS, "NotificationClosed") => {
            let server = m.arg(0).and_then(Value::as_u32)?;
            ids.retain(|(_, s)| *s != server);
            None
        }
        Way::Server if m.is_signal(NOTIFICATIONS, "ActionInvoked") => {
            let server = m.arg(0).and_then(Value::as_u32)?;
            let key = m.arg(1).and_then(Value::as_str)?;
            let (id, _) = ids.iter().find(|(_, s)| *s == server)?;
            Some(NotificationActionEvent { notification_id: *id, action_id: action(key) })
        }
        Way::Portal if m.is_signal(PORTAL_NOTIFICATION, "ActionInvoked") => {
            let id = m.arg(0).and_then(Value::as_str)?.strip_prefix("kompoz-")?.parse().ok()?;
            let key = m.arg(1).and_then(Value::as_str)?;
            Some(NotificationActionEvent { notification_id: id, action_id: action(key) })
        }
        _ => None,
    }
}

fn send(
    shared: &Shared,
    server: &Server,
    bus: &mut Connection,
    ids: &mut Vec<(i32, u32)>,
    op: Op,
) -> Result<(), super::dbus::Error> {
    let importance = |n: &Notification| {
        let channel =
            if n.channel_id.is_empty() { kompoz_ui::notifications::DEFAULT_CHANNEL_ID } else { &n.channel_id };
        lock(&shared.channels).get(channel).copied().unwrap_or_default()
    };
    match (shared.way, op) {
        (Way::Server, Op::Show(id, n)) => {
            let replaces = ids.iter().find(|(i, _)| *i == id).map_or(0, |(_, s)| *s);
            let message = notify_message((&shared.app, &shared.app_id), server, &n, importance(&n), replaces);
            match bus.call(message, TIMEOUT) {
                Ok(reply) => {
                    if let Some(server_id) = reply.body.first().and_then(Value::as_u32) {
                        ids.retain(|(i, _)| *i != id);
                        ids.push((id, server_id));
                    }
                }
                Err(e @ (super::dbus::Error::Remote { .. } | super::dbus::Error::Timeout)) => {
                    log(&format!("kompoz: notifications: the server didn't show one: {e}"));
                }
                Err(e) => return Err(e),
            }
        }
        (Way::Server, Op::Close(id)) => {
            if let Some(at) = ids.iter().position(|(i, _)| *i == id) {
                let (_, server_id) = ids.remove(at);
                let close = Message::method_call(
                    Some(NOTIFICATIONS),
                    NOTIFICATIONS_PATH,
                    Some(NOTIFICATIONS),
                    "CloseNotification",
                )
                .with_body(vec![Value::Uint32(server_id)]);
                bus.send(&close)?;
            }
        }
        (Way::Portal, Op::Show(id, n)) => {
            let add = Message::method_call(Some(PORTAL), PORTAL_PATH, Some(PORTAL_NOTIFICATION), "AddNotification")
                .with_body(vec![Value::str(portal_id(id)), portal_notification(&n, importance(&n))]);
            bus.send(&add)?;
        }
        (Way::Portal, Op::Close(id)) => {
            let remove =
                Message::method_call(Some(PORTAL), PORTAL_PATH, Some(PORTAL_NOTIFICATION), "RemoveNotification")
                    .with_body(vec![Value::str(portal_id(id))]);
            bus.send(&remove)?;
        }
    }
    Ok(())
}

/// A button's text: a job's Cancel without one, "Cancel".
fn button_title(id: &str, title: &str) -> String {
    if title.is_empty() && id == FOREGROUND_JOB_CANCEL_ACTION { "Cancel".into() } else { title.to_string() }
}

/// The urgency (0 low, 1 normal, 2 critical) of a notification of `importance`.
fn urgency(n: &Notification, importance: NotificationImportance) -> u8 {
    match (n.r#type, importance) {
        (NotificationType::Error, _) => 2,
        (_, NotificationImportance::Min | NotificationImportance::Low) => 0,
        _ => 1,
    }
}

/// `Notify(app_name, replaces_id, app_icon, summary, body, actions, hints, expire_timeout)` of notification `n`.
pub fn notify_message(
    (app, app_id): (&str, &str),
    server: &Server,
    n: &Notification,
    importance: NotificationImportance,
    replaces: u32,
) -> Message {
    let icon = match n.r#type {
        NotificationType::Info => "dialog-information",
        NotificationType::Warning => "dialog-warning",
        NotificationType::Error => "dialog-error",
        NotificationType::None => "",
    };
    let draws_value = DRAWS_VALUE.contains(&server.name.as_str());
    let body = if draws_value { n.message.clone() } else { n.message_with_progress() };
    let mut actions = Vec::new();
    if server.actions {
        actions.extend([Value::str("default"), Value::str("")]);
        for a in &n.actions {
            actions.extend([Value::str(a.id.as_str()), Value::str(button_title(&a.id, &a.title))]);
        }
    }
    let mut hints = vec![
        (Value::str("urgency"), Value::variant(Value::Byte(urgency(n, importance)))),
        (Value::str("desktop-entry"), Value::variant(Value::str(app_id))),
    ];
    if let Some(p) = n.progress {
        if let Some(percent) = p.percent() {
            hints.push((Value::str("value"), Value::variant(Value::Int32(percent))));
        }
        hints.push((Value::str("category"), Value::variant(Value::str("transfer"))));
    }
    if replaces != 0 || matches!(importance, NotificationImportance::Min | NotificationImportance::Low) {
        hints.push((Value::str("suppress-sound"), Value::variant(Value::Boolean(true))));
    }
    if n.ongoing {
        hints.push((Value::str("resident"), Value::variant(Value::Boolean(true))));
    }
    let timeout = if n.ongoing || n.progress.is_some() { 0 } else { -1 };
    Message::method_call(Some(NOTIFICATIONS), NOTIFICATIONS_PATH, Some(NOTIFICATIONS), "Notify").with_body(vec![
        Value::str(app),
        Value::Uint32(replaces),
        Value::str(icon),
        Value::str(n.title.as_str()),
        Value::str(body),
        Value::array(Type::String, actions),
        Value::dict(Type::String, Type::Variant, hints),
        Value::Int32(timeout),
    ])
}

/// The portal's notification (`a{sv}`): its title, its text (its progress written under it), its priority, its
/// default action and buttons.
pub fn portal_notification(n: &Notification, importance: NotificationImportance) -> Value {
    let priority = match (urgency(n, importance), importance) {
        (2, _) => "urgent",
        (_, NotificationImportance::High) => "high",
        (0, _) => "low",
        _ => "normal",
    };
    let buttons: Vec<Value> = n
        .actions
        .iter()
        .map(|a| {
            Value::dict(
                Type::String,
                Type::Variant,
                vec![
                    (Value::str("label"), Value::variant(Value::str(button_title(&a.id, &a.title)))),
                    (Value::str("action"), Value::variant(Value::str(a.id.as_str()))),
                ],
            )
        })
        .collect();
    let mut entries = vec![
        (Value::str("title"), Value::variant(Value::str(n.title.as_str()))),
        (Value::str("body"), Value::variant(Value::str(n.message_with_progress()))),
        (Value::str("priority"), Value::variant(Value::str(priority))),
        (Value::str("default-action"), Value::variant(Value::str("default"))),
    ];
    if !buttons.is_empty() {
        let button = Type::Array(Box::new(Type::DictEntry(Box::new(Type::String), Box::new(Type::Variant))));
        entries.push((Value::str("buttons"), Value::variant(Value::array(button, buttons))));
    }
    Value::dict(Type::String, Type::Variant, entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_ui::notifications::{NotificationAction, NotificationProgress};

    fn copying() -> Notification {
        Notification {
            actions: vec![NotificationAction { id: FOREGROUND_JOB_CANCEL_ACTION.into(), title: String::new() }],
            progress: Some(NotificationProgress { progress: 2, max: 5, indeterminate: false }),
            ongoing: true,
            ..Notification::new("Kopyalanıyor", "a.txt", NotificationType::None)
        }
    }

    #[test]
    fn a_notify_has_buttons_progress_and_stays() {
        let kde = Server { name: "Plasma".into(), actions: true };
        let m = notify_message(("Raf", "dev.raf"), &kde, &copying(), NotificationImportance::Low, 9);
        assert_eq!(m.signature(), "susssasa{sv}i");
        assert_eq!(m.arg(0).and_then(Value::as_str), Some("Raf"));
        assert_eq!(m.arg(1).and_then(Value::as_u32), Some(9));
        assert_eq!(m.arg(4).and_then(Value::as_str), Some("a.txt\n40%"));
        let actions: Vec<&str> = m.arg(5).and_then(Value::items).unwrap().iter().filter_map(Value::as_str).collect();
        assert_eq!(actions, ["default", "", FOREGROUND_JOB_CANCEL_ACTION, "Cancel"]);
        let hints = m.arg(6).unwrap();
        assert_eq!(hints.get("value").map(|v| v.unwrap_variants().as_i32()), Some(Some(40)));
        assert_eq!(hints.get("urgency").map(|v| v.unwrap_variants().as_u8()), Some(Some(0)));
        assert_eq!(hints.get("resident").map(|v| v.unwrap_variants().as_bool()), Some(Some(true)));
        assert_eq!(hints.get("suppress-sound").map(|v| v.unwrap_variants().as_bool()), Some(Some(true)));
        assert_eq!(hints.get("desktop-entry").map(|v| v.unwrap_variants().as_str()), Some(Some("dev.raf")));
        assert_eq!(m.arg(7).and_then(Value::as_i32), Some(0));
        // dunst draws the bar: the text alone; a server without buttons is given none.
        let dunst = Server { name: "dunst".into(), actions: false };
        let m = notify_message(("Raf", "dev.raf"), &dunst, &copying(), NotificationImportance::Default, 0);
        assert_eq!(m.arg(4).and_then(Value::as_str), Some("a.txt"));
        assert_eq!(m.arg(5).and_then(Value::items).map(<[Value]>::len), Some(0));
        assert!(m.arg(6).unwrap().get("suppress-sound").is_none());
    }

    #[test]
    fn the_portals_notification() {
        let v = portal_notification(&copying(), NotificationImportance::High);
        assert_eq!(v.get("body").map(|b| b.unwrap_variants().as_str()), Some(Some("a.txt\n40%")));
        assert_eq!(v.get("priority").map(|b| b.unwrap_variants().as_str()), Some(Some("high")));
        let buttons = v.get("buttons").unwrap().unwrap_variants().items().unwrap();
        assert_eq!(buttons[0].get("label").map(|b| b.unwrap_variants().as_str()), Some(Some("Cancel")));
        assert_eq!(
            buttons[0].get("action").map(|b| b.unwrap_variants().as_str()),
            Some(Some(FOREGROUND_JOB_CANCEL_ACTION))
        );
    }

    #[test]
    fn signals_are_the_apps_ids() {
        let mut ids = vec![(7, 31), (8, 32)];
        let invoked = Message::signal(NOTIFICATIONS_PATH, NOTIFICATIONS, "ActionInvoked")
            .with_body(vec![Value::Uint32(31), Value::str("default")]);
        let e = heard(Way::Server, &invoked, &mut ids).unwrap();
        assert_eq!((e.notification_id, e.action_id.as_str()), (7, ""));
        let invoked = Message::signal(NOTIFICATIONS_PATH, NOTIFICATIONS, "ActionInvoked")
            .with_body(vec![Value::Uint32(32), Value::str("open")]);
        assert_eq!(heard(Way::Server, &invoked, &mut ids).unwrap().action_id, "open");
        let closed = Message::signal(NOTIFICATIONS_PATH, NOTIFICATIONS, "NotificationClosed")
            .with_body(vec![Value::Uint32(31), Value::Uint32(2)]);
        assert!(heard(Way::Server, &closed, &mut ids).is_none());
        assert_eq!(ids, [(8, 32)]);
        let portal = Message::signal(PORTAL_PATH, PORTAL_NOTIFICATION, "ActionInvoked").with_body(vec![
            Value::str("kompoz-12"),
            Value::str("undo"),
            Value::array(Type::Variant, vec![]),
        ]);
        let e = heard(Way::Portal, &portal, &mut ids).unwrap();
        assert_eq!((e.notification_id, e.action_id.as_str()), (12, "undo"));
    }
}
