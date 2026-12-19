//! The app's notifications' Linux backend (the desktop's notification server, the portal's inside Flatpak, through
//! KompozR's own D-Bus client) on a D-Bus of the test's own, where the test plays the server and the portal: shown,
//! updated in place, their buttons and clicks told as the app's ids, taken away. One thread, in sequence.
//!
//! Without dbus-daemon they are skipped, unless `KOMPOZ_DBUS_REQUIRED=1` (CI) makes that a failure.

#[cfg(target_os = "linux")]
mod linux {
    use kompoz_notifications::linux::{DesktopNotifications, Way};
    use kompoz_notifications::{
        Notification, NotificationAction, NotificationActionEvent, NotificationType, PlatformNotifications,
    };
    use kompoz_platform_sys::linux::dbus::testing::{TIMEOUT, TestBus};
    use kompoz_platform_sys::linux::dbus::{Message, MessageType, Type, Value};
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};
    use std::thread::JoinHandle;

    fn lock_send<T>(to: &Mutex<mpsc::Sender<T>>, value: T) {
        to.lock().unwrap_or_else(|e| e.into_inner()).send(value).unwrap();
    }

    /// The notification server's side (`way` Server) or the portal's (Portal), answering on the test's bus as the user
    /// would act: the first notification's "open" button pressed, then the notification itself clicked, after its
    /// update; what it was asked sent (the member, its arguments).
    fn notification_side(bus: &TestBus, portal: bool) -> (JoinHandle<()>, mpsc::Receiver<(String, Vec<Value>)>) {
        let mut b = bus.connect();
        let name = if portal { "org.freedesktop.portal.Desktop" } else { "org.freedesktop.Notifications" };
        assert_eq!(b.request_name(name, 4).unwrap(), 1);
        let (heard, hear) = mpsc::channel();
        let side = std::thread::spawn(move || {
            let mut shown = 0;
            while let Ok(Some(m)) = b.read(Some(TIMEOUT), None) {
                if m.kind != MessageType::MethodCall || b.answer_peer(&m).unwrap() {
                    continue;
                }
                let member = m.member.clone().unwrap_or_default();
                let path = m.path.clone().unwrap_or_default();
                let interface = m.interface.clone().unwrap_or_default();
                let signal =
                    |member: &str, body: Vec<Value>| Message::signal(&path, &interface, member).with_body(body);
                match member.as_str() {
                    "GetServerInformation" => b
                        .reply(&m, ["Test server", "KompozR", "1", "1.2"].into_iter().map(Value::str).collect())
                        .unwrap(),
                    "GetCapabilities" => {
                        let caps = ["body", "actions"].into_iter().map(Value::str).collect();
                        b.reply(&m, vec![Value::array(Type::String, caps)]).unwrap()
                    }
                    "Notify" | "AddNotification" => {
                        shown += 1;
                        if member == "Notify" {
                            // (as servers do: a replaced one keeps its id)
                            let replaces = m.arg(1).and_then(Value::as_u32).unwrap_or(0);
                            let id = if replaces != 0 { replaces } else { 40 + shown };
                            b.reply(&m, vec![Value::Uint32(id)]).unwrap();
                        }
                        let (id, open, default) = if portal {
                            (vec![Value::str("kompoz-1")], Value::str("open"), Value::str("default"))
                        } else {
                            (vec![Value::Uint32(41)], Value::str("open"), Value::str("default"))
                        };
                        let invoked = |key: Value| {
                            let mut body = id.clone();
                            body.push(key);
                            if portal {
                                body.push(Value::array(Type::Variant, vec![]));
                            }
                            signal("ActionInvoked", body)
                        };
                        match shown {
                            1 => drop(b.send(&invoked(open)).unwrap()),
                            2 => drop(b.send(&invoked(default)).unwrap()),
                            _ => {}
                        }
                        heard.send((member, m.body.clone())).unwrap();
                    }
                    "CloseNotification" | "RemoveNotification" => {
                        if member == "CloseNotification" {
                            b.reply(&m, vec![]).unwrap();
                        }
                        heard.send((member, m.body.clone())).unwrap();
                        return;
                    }
                    _ => b.reply_error(&m, "org.freedesktop.DBus.Error.UnknownMethod", "no").unwrap(),
                }
            }
        });
        (side, hear)
    }

    /// The app's notifications on the desktop's server and on the portal: shown, updated in place (the server's id
    /// as `replaces_id`, the portal's id again), their buttons and clicks told as the app's ids, taken away.
    pub fn app_notifications_on_the_bus() {
        for portal in [false, true] {
            let Some(bus) = TestBus::start() else { return };
            let (side, hear) = notification_side(&bus, portal);
            let (told, told_here) = mpsc::channel::<NotificationActionEvent>();
            let told = Mutex::new(told);
            let on_action = Arc::new(move |e| lock_send(&told, e));
            let way = if portal { Way::Portal } else { Way::Server };
            let n = DesktopNotifications::new(&bus.address, "KompozR test", "dev.kompozr.test", way, on_action);
            let mut first = Notification::new("Bitti", "3 dosya kopyalandı", NotificationType::None);
            first.actions = vec![NotificationAction { id: "open".into(), title: "Aç".into() }];
            n.notify(1, &first);
            let (member, args) = hear.recv_timeout(TIMEOUT).unwrap();
            let e = told_here.recv_timeout(TIMEOUT).unwrap();
            assert_eq!((e.notification_id, e.action_id.as_str()), (1, "open"));
            if portal {
                assert_eq!(member, "AddNotification");
                assert_eq!(args[0].as_str(), Some("kompoz-1"));
                assert_eq!(args[1].get("title").map(|v| v.unwrap_variants().as_str()), Some(Some("Bitti")));
                let buttons = args[1].get("buttons").unwrap().unwrap_variants().items().unwrap();
                assert_eq!(buttons[0].get("label").map(|v| v.unwrap_variants().as_str()), Some(Some("Aç")));
            } else {
                assert_eq!(member, "Notify");
                assert_eq!(args[0].as_str(), Some("KompozR test"));
                assert_eq!(args[1].as_u32(), Some(0));
                let actions: Vec<_> = args[5].items().unwrap().iter().filter_map(Value::as_str).collect();
                assert_eq!(actions, ["default", "", "open", "Aç"]);
            }
            // An update: in place.
            n.notify(1, &Notification::new("Bitti", "4 dosya kopyalandı", NotificationType::None));
            let (_, args) = hear.recv_timeout(TIMEOUT).unwrap();
            if portal {
                assert_eq!(args[0].as_str(), Some("kompoz-1"));
            } else {
                assert_eq!((args[1].as_u32(), args[4].as_str()), (Some(41), Some("4 dosya kopyalandı")));
            }
            let e = told_here.recv_timeout(TIMEOUT).unwrap();
            assert_eq!((e.notification_id, e.action_id.as_str()), (1, ""));
            n.cancel(1);
            let (member, args) = hear.recv_timeout(TIMEOUT).unwrap();
            if portal {
                assert_eq!((member.as_str(), args[0].as_str()), ("RemoveNotification", Some("kompoz-1")));
            } else {
                assert_eq!((member.as_str(), args[0].as_u32()), ("CloseNotification", Some(41)));
            }
            side.join().unwrap();
            n.stop();
        }
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    kompoz_platform_sys::linux::dbus::testing::run_tests(&[(
        "app_notifications_on_the_bus",
        linux::app_notifications_on_the_bus,
    )]);
}
