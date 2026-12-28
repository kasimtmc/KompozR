//! (stage 19) The app's own notifications on a Linux desktop (the library's `PlatformNotifications`), on the session bus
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
//! (stage 20) The app's icon: `app_icon` is the name the app's icon is installed under — its id, as `kompoz package
//! linux` installs it (the desktop entry `<id>.desktop` with `Icon=<id>`, the hicolor theme's `apps/<id>.png`) —
//! where an icon theme directory of `XDG_DATA_HOME` and `XDG_DATA_DIRS` has it, else the file beside the program of a
//! package not installed (a .tar.gz unpacked, an AppImage: `../share/icons/hicolor/*/apps/<id>.png`, as a `file://`
//! URI); the `desktop-entry` hint is the app's id. Run from its build folder (`cargo run`), with no icon installed,
//! the app's icon is sent instead (the `image-data` hint: its own, else its window's, else its tray icon's), and `app_icon` is its type's icon
//! (`dialog-information` for Info and None, `dialog-warning`, `dialog-error`). With its icon installed, a warning or
//! an error has its type's icon as the picture beside its text (the `image-path` hint) where it has none of its own.
//! A notification's own picture (`large_icon`) is the `image-data` hint, at most 256 pixels each way.
//!
//! The portal's (inside Flatpak: `FLATPAK_ID`, `/.flatpak-info`): `AddNotification` under `kompoz-<id>` (added again:
//! replaced), its buttons and default action the portal's, `RemoveNotification`, `ActionInvoked`; no progress bar
//! there (the text says it). The portal shows the Flatpak's own icon; a notification's own picture is its `icon`
//! (`("bytes", <PNG>)`).

pub use crate::icon::Pixels;
use crate::{
    FOREGROUND_JOB_CANCEL_ACTION, Notification, NotificationActionEvent, NotificationChannel, NotificationImportance,
    NotificationType, PlatformNotifications,
};
use kompoz_platform_sys::linux::dbus::{self, Connection, MatchRule, Message, MessageType, Type, Value};
use kompoz_platform_sys::linux::sys;
use kompoz_platform_sys::system::log;
use std::collections::HashMap;
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};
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

/// What the server is told of the app: its name (what its notifications are signed with), its id (the desktop
/// entry's name: the `desktop-entry` hint) and its icon.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct App {
    pub name: String,
    pub id: String,
    /// The app's icon as the server finds it (`app_icon`): the name it is installed under in the icon theme, or a
    /// `file://` URI; none: not installed.
    pub icon_name: Option<String>,
    /// Its pixels where it isn't installed (the `image-data` hint); none there: the app's icon as the platform
    /// painted it (its own, else its window's, else its tray icon's), if any.
    pub icon: Option<Pixels>,
}

impl App {
    /// The app named `name`, its id `id`, its icon looked for where it is installed ([`installed_icon`]).
    pub fn installed(name: &str, id: &str) -> App {
        App { name: name.to_string(), id: id.to_string(), icon_name: installed_icon(id), icon: None }
    }
}

/// Where the desktop looks for icons: `$XDG_DATA_HOME` (`~/.local/share`), then `$XDG_DATA_DIRS`
/// (`/usr/local/share:/usr/share`).
fn data_dirs() -> Vec<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    let mut dirs = Vec::new();
    match var("XDG_DATA_HOME") {
        Some(home) => dirs.push(PathBuf::from(home)),
        None => dirs.extend(var("HOME").map(|home| Path::new(&home).join(".local/share"))),
    }
    let system = var("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    dirs.extend(std::env::split_paths(&system).filter(|d| d.is_absolute()));
    dirs
}

/// The app's icon (app id `id`) as the notification server finds it: its name where an icon theme directory has it
/// installed ([`find_icon`] over the desktop's data directories), else the file of a package beside the program; none
/// where neither has it (run from its build folder).
pub fn installed_icon(id: &str) -> Option<String> {
    let beside = kompoz_platform_sys::system::program_directory().map(|bin| bin.join("..").join("share"));
    find_icon(id, &data_dirs(), beside.as_deref())
}

/// The icon named `id` in `data_dirs` (`icons/hicolor/<size>/apps/<id>.png` or `.svg`, `pixmaps/<id>.*`): its name;
/// else the biggest of `share`'s hicolor ones (a package's beside its program, not installed): its `file://` URI.
pub fn find_icon(id: &str, data_dirs: &[PathBuf], share: Option<&Path>) -> Option<String> {
    if id.is_empty() || id.contains('/') {
        return None;
    }
    let files = |hicolor: &Path| -> Vec<(u32, PathBuf)> {
        let Ok(sizes) = std::fs::read_dir(hicolor) else { return Vec::new() };
        let mut found = Vec::new();
        for size in sizes.flatten() {
            let name = size.file_name().to_string_lossy().into_owned();
            // (`48x48`; `scalable` the biggest)
            let px = match name.as_str() {
                "scalable" => u32::MAX,
                _ => name.split('x').next().and_then(|n| n.parse().ok()).unwrap_or(0),
            };
            for ext in ["png", "svg"] {
                let file = size.path().join("apps").join(format!("{id}.{ext}"));
                if file.is_file() {
                    found.push((px, file));
                }
            }
        }
        found
    };
    let themed = data_dirs.iter().any(|dir| {
        !files(&dir.join("icons/hicolor")).is_empty()
            || ["png", "svg", "xpm"].iter().any(|ext| dir.join("pixmaps").join(format!("{id}.{ext}")).is_file())
    });
    if themed {
        return Some(id.to_string());
    }
    let (_, file) = files(&share?.join("icons/hicolor")).into_iter().max_by_key(|(px, _)| *px)?;
    let file = std::fs::canonicalize(&file).unwrap_or(file);
    Some(format!("file://{}", file.display()))
}

/// What the app asked, for the bus's thread.
enum Op {
    Show(i32, Box<Shown>),
    Close(i32),
}

/// A notification to show, its pictures' pixels read on the app's thread (a bitmap the renderer drew into is read
/// back there).
struct Shown {
    notification: Notification,
    large: Option<Pixels>,
    app_icon: Option<Pixels>,
}

struct Shared {
    app: App,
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
        let address = dbus::session_bus_address()?;
        let way = if in_flatpak() { Way::Portal } else { Way::Server };
        let deliver = Arc::new(crate::deliver_notification_action);
        let app = App::installed(&kompoz_platform_sys::system::app_name(), &kompoz_platform_sys::system::app_id());
        Some(Arc::new(DesktopNotifications::with_app(&address, app, way, deliver)))
    });
    one.clone().map(|n| n as Arc<dyn PlatformNotifications>)
}

impl DesktopNotifications {
    /// Started for the app named `app` (its id `app_id`: the desktop entry's name; its icon looked for where it is
    /// installed), on the bus at `address`, `way`; `on_action` called on the bus's thread as the user does something
    /// with one.
    pub fn new(
        address: &str,
        app: &str,
        app_id: &str,
        way: Way,
        on_action: Arc<dyn Fn(NotificationActionEvent) + Send + Sync>,
    ) -> DesktopNotifications {
        DesktopNotifications::with_app(address, App::installed(app, app_id), way, on_action)
    }

    /// (stage 20) Started for `app` (its name, id and icon as given), as [`new`](Self::new).
    pub fn with_app(
        address: &str,
        app: App,
        way: Way,
        on_action: Arc<dyn Fn(NotificationActionEvent) + Send + Sync>,
    ) -> DesktopNotifications {
        let shared = Arc::new(Shared {
            app,
            way,
            running: AtomicBool::new(true),
            ops: Mutex::new(Vec::new()),
            channels: Mutex::new(HashMap::new()),
            on_action,
        });
        let thread = (|| {
            let wake = Arc::new(sys::eventfd().ok()?);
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
            let _ = sys::eventfd_write(wake.as_fd(), 1);
        }
    }

    /// Stopped (what was asked before sent first), its thread joined.
    pub fn stop(&self) {
        self.shared.running.store(false, Ordering::SeqCst);
        if let Some((wake, thread)) = lock(&self.thread).take() {
            let _ = sys::eventfd_write(wake.as_fd(), 1);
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
        let large = notification.large_icon.as_ref().and_then(Pixels::of_bitmap);
        let app = &self.shared.app;
        let app_icon = match (&app.icon_name, &app.icon) {
            (Some(_), _) => None,
            (None, Some(icon)) => Some(icon.clone()),
            (None, None) => Pixels::app_icon(),
        };
        self.push(Op::Show(id, Box::new(Shown { notification: notification.clone(), large, app_icon })));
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
) -> Result<(), dbus::Error> {
    let importance = |n: &Notification| {
        let channel = if n.channel_id.is_empty() { crate::DEFAULT_CHANNEL_ID } else { &n.channel_id };
        lock(&shared.channels).get(channel).copied().unwrap_or_default()
    };
    match (shared.way, op) {
        (Way::Server, Op::Show(id, shown)) => {
            let replaces = ids.iter().find(|(i, _)| *i == id).map_or(0, |(_, s)| *s);
            let Shown { notification: n, large, app_icon } = *shown;
            let app = App { icon: app_icon, ..shared.app.clone() };
            let message = notify_message(&app, server, &n, large.as_ref(), importance(&n), replaces);
            match bus.call(message, TIMEOUT) {
                Ok(reply) => {
                    if let Some(server_id) = reply.body.first().and_then(Value::as_u32) {
                        ids.retain(|(i, _)| *i != id);
                        ids.push((id, server_id));
                    }
                }
                Err(e @ (dbus::Error::Remote { .. } | dbus::Error::Timeout)) => {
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
        (Way::Portal, Op::Show(id, shown)) => {
            let n = &shown.notification;
            let add = Message::method_call(Some(PORTAL), PORTAL_PATH, Some(PORTAL_NOTIFICATION), "AddNotification")
                .with_body(vec![
                    Value::str(portal_id(id)),
                    portal_notification(n, shown.large.as_ref(), importance(n)),
                ]);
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

/// The `image-data` hint's value of `p`: `(iiibiiay)`, its width, height, row stride, alpha, bits a sample,
/// channels, pixels.
fn image_data(p: &Pixels) -> Value {
    Value::Struct(vec![
        Value::Int32(p.width),
        Value::Int32(p.height),
        Value::Int32(p.width * 4),
        Value::Boolean(true),
        Value::Int32(8),
        Value::Int32(4),
        Value::Array(Type::Byte, p.rgba.iter().map(|&b| Value::Byte(b)).collect()),
    ])
}

/// `Notify(app_name, replaces_id, app_icon, summary, body, actions, hints, expire_timeout)` of notification `n` of
/// `app`, `large` its own picture's pixels.
pub fn notify_message(
    app: &App,
    server: &Server,
    n: &Notification,
    large: Option<&Pixels>,
    importance: NotificationImportance,
    replaces: u32,
) -> Message {
    let type_icon = match n.r#type {
        NotificationType::None | NotificationType::Info => "dialog-information",
        NotificationType::Warning => "dialog-warning",
        NotificationType::Error => "dialog-error",
    };
    let icon = app.icon_name.as_deref().unwrap_or(type_icon);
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
        (Value::str("desktop-entry"), Value::variant(Value::str(app.id.as_str()))),
    ];
    let picture = large.or(if app.icon_name.is_none() { app.icon.as_ref() } else { None });
    if let Some(p) = picture {
        hints.push((Value::str("image-data"), Value::variant(image_data(p))));
    } else if app.icon_name.is_some() && matches!(n.r#type, NotificationType::Warning | NotificationType::Error) {
        hints.push((Value::str("image-path"), Value::variant(Value::str(type_icon))));
    }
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
        Value::str(app.name.as_str()),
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
/// default action and buttons, its own picture (`large`: its `icon`, a serialized GIcon `("bytes", <PNG>)`; none:
/// the portal shows the Flatpak's icon).
pub fn portal_notification(n: &Notification, large: Option<&Pixels>, importance: NotificationImportance) -> Value {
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
    if let Some(p) = large {
        let png = p.png().into_iter().map(Value::Byte).collect();
        let icon = Value::Struct(vec![Value::str("bytes"), Value::variant(Value::Array(Type::Byte, png))]);
        entries.push((Value::str("icon"), Value::variant(icon)));
    }
    Value::dict(Type::String, Type::Variant, entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NotificationAction, NotificationProgress};

    fn copying() -> Notification {
        Notification {
            actions: vec![NotificationAction { id: FOREGROUND_JOB_CANCEL_ACTION.into(), title: String::new() }],
            progress: Some(NotificationProgress { progress: 2, max: 5, indeterminate: false }),
            ongoing: true,
            ..Notification::new("Kopyalanıyor", "a.txt", NotificationType::None)
        }
    }

    /// An app whose icon is installed under its id.
    fn raf() -> App {
        App { name: "Raf".into(), id: "dev.raf".into(), icon_name: Some("dev.raf".into()), icon: None }
    }

    fn red(size: i32) -> Pixels {
        Pixels::new(size, size, &[255, 0, 0, 255].repeat((size * size) as usize)).unwrap()
    }

    /// The `image-data` hint's width, height, stride, alpha and number of bytes; none without it.
    fn image_data_of(m: &Message) -> Option<(i32, i32, i32, bool, usize)> {
        let f = m.arg(6)?.get("image-data")?.unwrap_variants().fields()?.to_vec();
        Some((f[0].as_i32()?, f[1].as_i32()?, f[2].as_i32()?, f[3].as_bool()?, f[6].items()?.len()))
    }

    /// (stage 20) The app's own icon by default: its installed name as `app_icon`, its id as `desktop-entry`; not
    /// installed, the app's icon as `image-data` (else its type's icon); a notification's own picture as
    /// `image-data` everywhere; a warning's icon as `image-path` beside an installed app's.
    #[test]
    fn a_notify_has_the_apps_icon_and_its_own_picture() {
        let kde = Server { name: "Plasma".into(), actions: true };
        let info = Notification::new("Bitti", "", NotificationType::Info);
        let m = notify_message(&raf(), &kde, &info, None, NotificationImportance::Default, 0);
        assert_eq!(m.arg(2).and_then(Value::as_str), Some("dev.raf"));
        assert_eq!(m.arg(6).unwrap().get("desktop-entry").map(|v| v.unwrap_variants().as_str()), Some(Some("dev.raf")));
        assert_eq!(image_data_of(&m), None);
        assert!(m.arg(6).unwrap().get("image-path").is_none());
        // A warning: the app's icon, the warning's beside it.
        let warning = Notification::new("Disk", "dolu", NotificationType::Warning);
        let m = notify_message(&raf(), &kde, &warning, None, NotificationImportance::Default, 0);
        assert_eq!(m.arg(2).and_then(Value::as_str), Some("dev.raf"));
        assert_eq!(
            m.arg(6).unwrap().get("image-path").map(|v| v.unwrap_variants().as_str()),
            Some(Some("dialog-warning"))
        );
        // Its own picture: image-data, no image-path.
        let m = notify_message(&raf(), &kde, &warning, Some(&red(3)), NotificationImportance::Default, 0);
        assert_eq!(image_data_of(&m), Some((3, 3, 12, true, 36)));
        assert!(m.arg(6).unwrap().get("image-path").is_none());
        // Not installed (`cargo run`): the window's icon as image-data, the type's icon as app_icon.
        let unpackaged = App { icon_name: None, icon: Some(red(2)), ..raf() };
        let m = notify_message(&unpackaged, &kde, &info, None, NotificationImportance::Default, 0);
        assert_eq!(m.arg(2).and_then(Value::as_str), Some("dialog-information"));
        assert_eq!(image_data_of(&m), Some((2, 2, 8, true, 16)));
        let m = notify_message(&unpackaged, &kde, &info, Some(&red(4)), NotificationImportance::Default, 0);
        assert_eq!(image_data_of(&m).map(|d| d.0), Some(4));
        // Neither installed nor a window's icon: the type's icon alone (None's too).
        let bare = App { icon: None, ..unpackaged };
        let none = Notification::new("Bitti", "", NotificationType::None);
        let m = notify_message(&bare, &kde, &none, None, NotificationImportance::Default, 0);
        assert_eq!(m.arg(2).and_then(Value::as_str), Some("dialog-information"));
        assert_eq!(image_data_of(&m), None);
        let error = Notification::new("Hata", "", NotificationType::Error);
        let m = notify_message(&bare, &kde, &error, None, NotificationImportance::Default, 0);
        assert_eq!(m.arg(2).and_then(Value::as_str), Some("dialog-error"));
        assert!(m.arg(6).unwrap().get("image-path").is_none());
        // The portal: its own picture a serialized GIcon of PNG bytes.
        let v = portal_notification(&info, Some(&red(2)), NotificationImportance::Default);
        let icon = v.get("icon").unwrap().unwrap_variants().fields().unwrap();
        assert_eq!(icon[0].as_str(), Some("bytes"));
        let png: Vec<u8> = icon[1].unwrap_variants().items().unwrap().iter().filter_map(Value::as_u8).collect();
        assert_eq!(png, red(2).png());
        assert!(portal_notification(&info, None, NotificationImportance::Default).get("icon").is_none());
    }

    /// (stage 20) The app's icon found where it is installed (its name), else beside the program (a file URI).
    #[test]
    fn the_apps_icon_is_found_where_it_is_installed() {
        let root = std::env::temp_dir().join(format!("kompoz-notify-icon-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let file = |path: &str| {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"png").unwrap();
        };
        file("home/icons/hicolor/48x48/apps/dev.other.png");
        file("usr/icons/hicolor/scalable/apps/dev.raf.svg");
        file("pixmaps-only/pixmaps/dev.pix.png");
        file("bundle/share/icons/hicolor/32x32/apps/dev.bundled.png");
        file("bundle/share/icons/hicolor/256x256/apps/dev.bundled.png");
        let dirs = [root.join("home"), root.join("usr"), root.join("pixmaps-only")];
        let share = root.join("bundle/share");
        assert_eq!(find_icon("dev.raf", &dirs, Some(&share)).as_deref(), Some("dev.raf"));
        assert_eq!(find_icon("dev.pix", &dirs, None).as_deref(), Some("dev.pix"));
        let bundled = std::fs::canonicalize(share.join("icons/hicolor/256x256/apps/dev.bundled.png")).unwrap();
        assert_eq!(find_icon("dev.bundled", &dirs, Some(&share)), Some(format!("file://{}", bundled.display())));
        assert_eq!(find_icon("dev.missing", &dirs, Some(&share)), None);
        assert_eq!(find_icon("../dev.raf", &dirs, None), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_notify_has_buttons_progress_and_stays() {
        let kde = Server { name: "Plasma".into(), actions: true };
        let m = notify_message(&raf(), &kde, &copying(), None, NotificationImportance::Low, 9);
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
        let m = notify_message(&raf(), &dunst, &copying(), None, NotificationImportance::Default, 0);
        assert_eq!(m.arg(4).and_then(Value::as_str), Some("a.txt"));
        assert_eq!(m.arg(5).and_then(Value::items).map(<[Value]>::len), Some(0));
        assert!(m.arg(6).unwrap().get("suppress-sound").is_none());
    }

    #[test]
    fn the_portals_notification() {
        let v = portal_notification(&copying(), None, NotificationImportance::High);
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
