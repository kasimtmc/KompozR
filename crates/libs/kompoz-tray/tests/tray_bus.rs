//! The tray's Linux backend (a StatusNotifierItem per icon, its menu over dbusmenu, its notifications through the
//! desktop's notification server, KompozR's own D-Bus client) on a D-Bus of the test's own, where the test plays the
//! tray's watcher, its host and the notification server. (Stage 20 WP4c: moved here from kompoz-platform's D-Bus
//! tests with the tray.)
//!
//! Without dbus-daemon it is skipped, unless `KOMPOZ_DBUS_REQUIRED=1` (CI) makes that a failure.

#[cfg(target_os = "linux")]
mod linux {
    use kompoz_notifications::{Notification, NotificationType};
    use kompoz_platform::app::{TrayImage, TrayMenuItem};
    use kompoz_platform_sys::linux::dbus::testing::{TIMEOUT, TestBus, wait_for};
    use kompoz_platform_sys::linux::dbus::{Connection, MatchRule, Message, MessageType, Type, Value};
    use kompoz_tray::linux::StatusNotifier;
    use kompoz_tray::{TrayEvent, TrayIcon};
    use kompoz_ui::input::{Key, KeyModifiers};
    use kompoz_ui::window::MenuItemKind;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, mpsc};
    use std::thread::JoinHandle;
    use std::time::Duration;

    /// What the tray's side heard: icons registered (the item's sender and path), notifications (their arguments).
    #[derive(Debug)]
    enum Heard {
        Registered(String, String),
        Notified(Vec<Value>),
    }

    /// The tray's StatusNotifierWatcher and the notifications' server on one connection of the test's own, until
    /// `stop`; what it heard sent. The notifications' server answers ids from 1, then plays the user: the first
    /// clicked (its "default" action), another action of it invoked; the second closed, then "clicked" (too late:
    /// nothing); another app's notification clicked.
    fn tray_side(address: String, stop: Arc<AtomicBool>, heard: mpsc::Sender<Heard>) -> JoinHandle<()> {
        std::thread::spawn(move || {
            let mut notified = 0u32;
            let mut b = Connection::open(&address).unwrap();
            assert_eq!(b.request_name("org.kde.StatusNotifierWatcher", 4).unwrap(), 1);
            assert_eq!(b.request_name("org.freedesktop.Notifications", 4).unwrap(), 1);
            while !stop.load(Ordering::SeqCst) {
                let Some(m) = b.read(Some(Duration::from_millis(50)), None).unwrap() else { continue };
                if m.kind != MessageType::MethodCall || b.answer_peer(&m).unwrap() {
                    continue;
                }
                match m.member.as_deref().unwrap() {
                    "RegisterStatusNotifierItem" => {
                        let path = m.arg(0).and_then(Value::as_str).unwrap_or("").to_string();
                        heard.send(Heard::Registered(m.sender.clone().unwrap_or_default(), path)).unwrap();
                        b.reply(&m, vec![]).unwrap();
                    }
                    "Notify" => {
                        heard.send(Heard::Notified(m.body.clone())).unwrap();
                        notified += 1;
                        b.reply(&m, vec![Value::Uint32(notified)]).unwrap();
                        let signal = |member: &str, body: Vec<Value>| {
                            Message::signal("/org/freedesktop/Notifications", "org.freedesktop.Notifications", member)
                                .with_body(body)
                        };
                        let invoked =
                            |id: u32, key: &str| signal("ActionInvoked", vec![Value::Uint32(id), Value::str(key)]);
                        if notified == 1 {
                            b.send(&invoked(1, "default")).unwrap();
                            b.send(&invoked(1, "reply")).unwrap();
                        } else {
                            b.send(&signal("NotificationClosed", vec![Value::Uint32(2), Value::Uint32(2)])).unwrap();
                            b.send(&invoked(2, "default")).unwrap();
                            b.send(&invoked(99, "default")).unwrap();
                        }
                    }
                    _ => b.reply_error(&m, "org.freedesktop.DBus.Error.UnknownMethod", "no").unwrap(),
                }
            }
        })
    }

    /// A tray icon as the app core gives it: a red picture, a tooltip, a menu (an item with a mnemonic and a
    /// shortcut, a checkbox checked, a separator, a submenu).
    fn tray_icon(tooltip: &str) -> TrayIcon {
        let item = |kind, text: &str, items| TrayMenuItem {
            kind,
            text: text.to_string(),
            enabled: true,
            mnemonic: None,
            shortcut: None,
            icon: None,
            items,
            placement: Default::default(),
            role: None,
        };
        let mut open = item(MenuItemKind::Item, "Open", vec![]);
        open.mnemonic = Some('O');
        open.shortcut = Some((KeyModifiers::Ctrl, kompoz_platform::app::key_name(Key::Q)));
        TrayIcon {
            id: 7,
            images: vec![TrayImage { width: 2, height: 1, rgba: vec![255, 0, 0, 255, 255, 0, 0, 255] }],
            tooltip: tooltip.into(),
            menu: vec![
                open,
                item(MenuItemKind::Checkbox { checked: true }, "Check", vec![]),
                item(MenuItemKind::Separator, "", vec![]),
                item(MenuItemKind::Menu, "More", vec![item(MenuItemKind::Item, "Quit", vec![])]),
            ],
            single_click: false,
        }
    }

    /// The tray icon registered with a watcher that came after it (its NameOwnerChanged), its properties and menu
    /// read by the tray's host as KDE's reads them, its activation and its items' clicks told to the app (by where
    /// they are in the menu), a change signalled (no second registration), its notifications sent (a type's icon by
    /// its name; without one, the icon's picture) with the default action, a click on one its icon's on_action.
    pub fn tray_icons_and_notifications_on_the_bus() {
        let Some(bus) = TestBus::start() else { return };
        drop(bus.connect()); // (the bus listening)
        let told: Arc<Mutex<Vec<TrayEvent>>> = Arc::default();
        let tell = told.clone();
        let take = move || std::mem::take(&mut *told.lock().unwrap());
        let tray = StatusNotifier::new(
            "KompozR test",
            Some(bus.address.clone()),
            Arc::new(move |e| tell.lock().unwrap().push(e)),
        );
        tray.sync(&[tray_icon("KompozR")]);
        std::thread::sleep(Duration::from_millis(200));
        assert!(!tray.available(), "no watcher yet");
        let (heard, hear) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let side = tray_side(bus.address.clone(), stop.clone(), heard);
        let Ok(Heard::Registered(sender, path)) = hear.recv_timeout(TIMEOUT) else { panic!("not registered") };
        assert_eq!(path, "/StatusNotifierItem/7");
        assert!(wait_for(TIMEOUT, || tray.available()), "the watcher seen");
        // The host reads the item.
        let mut host = bus.connect();
        let rule = MatchRule::signal().sender(&sender);
        host.add_match(&rule).unwrap();
        let get = |host: &mut Connection, path: &str, iface: &str, name: &str| {
            host.get_property(&sender, path, iface, name, TIMEOUT).unwrap().unwrap_variants().clone()
        };
        let item = "org.kde.StatusNotifierItem";
        let tip = get(&mut host, &path, item, "ToolTip");
        assert_eq!(tip.fields().unwrap()[2].as_str(), Some("KompozR"));
        assert_eq!(get(&mut host, &path, item, "Status").as_str(), Some("Active"));
        let menu_path = match get(&mut host, &path, item, "Menu") {
            Value::ObjectPath(p) => p,
            other => panic!("{other:?}"),
        };
        let pixmaps = get(&mut host, &path, item, "IconPixmap");
        let first = &pixmaps.items().unwrap()[0];
        let [w, h, argb] = first.fields().unwrap() else { panic!("{first:?}") };
        assert_eq!((w.as_i32(), h.as_i32()), (Some(2), Some(1)));
        let bytes: Vec<u8> = argb.items().unwrap().iter().filter_map(Value::as_u8).collect();
        assert_eq!(bytes, [255, 255, 0, 0, 255, 255, 0, 0], "ARGB, network order");
        let all = host
            .call_method(&sender, &path, "org.freedesktop.DBus.Properties", "GetAll", vec![Value::str(item)], TIMEOUT)
            .unwrap();
        assert!(all[0].get("IconPixmap").is_some() && all[0].get("Menu").is_some());
        // Its menu, as dbusmenu lays it out.
        let menu = "com.canonical.dbusmenu";
        let layout_of = |host: &mut Connection| {
            let args = vec![Value::Int32(0), Value::Int32(-1), Value::array(Type::String, vec![])];
            host.call_method(&sender, &menu_path, menu, "GetLayout", args, TIMEOUT).unwrap()
        };
        let layout = layout_of(&mut host);
        assert_eq!(layout[0].as_u32(), Some(1), "its revision");
        let [_, _, children] = layout[1].fields().unwrap() else { panic!() };
        let children: Vec<Value> = children.items().unwrap().iter().map(|c| c.unwrap_variants().clone()).collect();
        assert_eq!(children.len(), 4);
        let props = |i: usize| children[i].fields().unwrap()[1].clone();
        assert_eq!(props(0).get("label").map(|v| v.unwrap_variants().clone()), Some(Value::str("_Open")));
        let shortcut = props(0).get("shortcut").unwrap().unwrap_variants().clone();
        let keys: Vec<&str> = shortcut.items().unwrap()[0].items().unwrap().iter().filter_map(Value::as_str).collect();
        assert_eq!(keys, ["Control", "q"]);
        assert_eq!(props(1).get("toggle-type").map(|v| v.unwrap_variants().clone()), Some(Value::str("checkmark")));
        assert_eq!(props(1).get("toggle-state").map(|v| v.unwrap_variants().clone()), Some(Value::Int32(1)));
        assert_eq!(props(2).get("type").map(|v| v.unwrap_variants().clone()), Some(Value::str("separator")));
        let sub = children[3].fields().unwrap()[2].items().unwrap()[0].unwrap_variants().clone();
        assert_eq!(
            sub.fields().unwrap()[1].get("label").map(|v| v.unwrap_variants().clone()),
            Some(Value::str("Quit"))
        );
        let sub_id = sub.fields().unwrap()[0].as_i32().unwrap();
        // Clicks: an item's, the submenu's item's, the icon's activation.
        let event = |host: &mut Connection, id: i32| {
            let args = vec![Value::Int32(id), Value::str("clicked"), Value::variant(Value::Int32(0)), Value::Uint32(0)];
            host.call_method(&sender, &menu_path, menu, "Event", args, TIMEOUT).unwrap();
        };
        let id_of = |i: usize| children[i].fields().unwrap()[0].as_i32().unwrap();
        event(&mut host, id_of(0));
        event(&mut host, sub_id);
        event(&mut host, id_of(2)); // (a separator: nothing)
        host.call_method(&sender, &path, item, "Activate", vec![Value::Int32(0), Value::Int32(0)], TIMEOUT).unwrap();
        // (KDE's: where the host has the icon, a panel's anchor; (0, 0) above is a host that doesn't know)
        let at = vec![Value::Int32(1800), Value::Int32(1060)];
        host.call_method(&sender, &path, item, "Activate", at, TIMEOUT).unwrap();
        let mut actions = Vec::new();
        assert!(wait_for(TIMEOUT, || {
            actions.extend(take());
            actions.len() >= 4
        }));
        assert_eq!(
            actions,
            [
                TrayEvent::MenuItem { tray: 7, path: vec![0] },
                TrayEvent::MenuItem { tray: 7, path: vec![3, 0] },
                TrayEvent::Action { tray: 7, at: None },
                TrayEvent::Action { tray: 7, at: Some(kompoz_graphics::IntOffset { x: 1800, y: 1060 }) },
            ]
        );
        // A change: signalled, its menu's revision moved on, not registered again.
        tray.sync(&[tray_icon("KompozR 2")]);
        let mut signals = Vec::new();
        assert!(
            wait_for(TIMEOUT, || {
                while let Ok(Some(m)) = host.read(Some(Duration::from_millis(10)), None) {
                    if m.kind == MessageType::Signal {
                        signals.push(m.member.clone().unwrap_or_default());
                    }
                }
                signals.iter().any(|s| s == "LayoutUpdated") && signals.iter().any(|s| s == "NewToolTip")
            }),
            "{signals:?}"
        );
        assert_eq!(layout_of(&mut host)[0].as_u32(), Some(2));
        let tip = get(&mut host, &path, item, "ToolTip");
        assert_eq!(tip.fields().unwrap()[2].as_str(), Some("KompozR 2"));
        // Notifications: Info's icon by its name; None's the tray icon's picture.
        tray.notify(&tray_icon("KompozR 2"), &Notification::new("Başlık", "İleti", NotificationType::Info));
        tray.notify(&tray_icon("KompozR 2"), &Notification::new("Plain", "text", NotificationType::None));
        let mut notified = Vec::new();
        while notified.len() < 2 {
            match hear.recv_timeout(TIMEOUT) {
                Ok(Heard::Notified(args)) => notified.push(args),
                Ok(other) => panic!("registered again: {other:?}"),
                Err(e) => panic!("no notification: {e}"),
            }
        }
        // A click on the first (its "default" action) is its tray icon's on_action; nothing else is.
        let mut clicked = Vec::new();
        assert!(wait_for(TIMEOUT, || {
            clicked.extend(take());
            !clicked.is_empty()
        }));
        std::thread::sleep(Duration::from_millis(300));
        clicked.extend(take());
        assert_eq!(clicked, [TrayEvent::Action { tray: 7, at: None }]);
        let info = &notified[0];
        assert_eq!(info[0].as_str(), Some("KompozR test"));
        let actions: Vec<&str> = info[5].items().unwrap().iter().filter_map(Value::as_str).collect();
        assert_eq!(actions, ["default", ""], "a click on it invokes its default action");
        assert_eq!(info[2].as_str(), Some("dialog-information"));
        assert_eq!((info[3].as_str(), info[4].as_str()), (Some("Başlık"), Some("İleti")));
        assert!(info[6].get("image-data").is_none());
        assert_eq!(info[7], Value::Int32(-1));
        let plain = &notified[1];
        assert_eq!(plain[2].as_str(), Some(""));
        let data = plain[6].get("image-data").expect("the icon's picture").unwrap_variants().clone();
        let f = data.fields().unwrap();
        assert_eq!(
            (f[0].as_i32(), f[1].as_i32(), f[2].as_i32(), f[3].as_bool()),
            (Some(2), Some(1), Some(8), Some(true))
        );
        drop(tray);
        stop.store(true, Ordering::SeqCst);
        side.join().unwrap();
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    kompoz_test_runner::run(&[(
        "tray_icons_and_notifications_on_the_bus",
        linux::tray_icons_and_notifications_on_the_bus,
    )]);
}
