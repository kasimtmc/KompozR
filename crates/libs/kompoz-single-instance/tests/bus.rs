//! A single instance's Linux claim (the session bus, through KompozR's own D-Bus client) on a D-Bus of the test's own,
//! where the test plays the desktop and a later launch.
//!
//! Without dbus-daemon it is skipped, unless `KOMPOZ_DBUS_REQUIRED=1` (CI) makes that a failure.

#[cfg(target_os = "linux")]
mod linux {
    use kompoz_platform_sys::linux::dbus::testing::{TIMEOUT, TestBus};
    use kompoz_platform_sys::linux::dbus::{Type, Value};
    use std::time::{Duration, Instant};

    /// (stage 19) A single instance on the bus: the first launch owns the app's id and hears a later one's command
    /// line, the desktop's `Activate` and `Open` (their tokens), and answers `Introspect` and `Ping`; the later launch
    /// is handed over.
    pub fn a_single_instance_hears_later_launches() {
        use kompoz_single_instance::linux::{FREEDESKTOP, bus_name, claim_on, object_path};
        use kompoz_ui::single_instance::SecondInstance;
        use kompoz_ui::single_instance::{Claim, take};
        let Some(bus) = TestBus::start() else { return };
        let name = bus_name("dev.kompozr.test.single");
        let first = SecondInstance { args: vec!["app".into()], ..Default::default() };
        assert_eq!(claim_on(bus.connect(), &name, &first), Claim::First);
        let later = SecondInstance {
            args: vec!["app".into(), "kompoz://item/7".into()],
            cwd: "/home/user".into(),
            activation_token: Some("wayland-token".into()),
        };
        assert_eq!(claim_on(bus.connect(), &name, &later), Claim::HandedOver);
        let heard = |count: usize| {
            let start = Instant::now();
            let mut all = Vec::new();
            while all.len() < count && start.elapsed() < TIMEOUT {
                all.extend(take());
                std::thread::sleep(Duration::from_millis(10));
            }
            all
        };
        assert_eq!(heard(1), vec![later]);
        let mut desktop = bus.connect();
        let path = object_path(&name);
        let data = Value::dict(
            Type::String,
            Type::Variant,
            vec![(Value::str("desktop-startup-id"), Value::variant(Value::str("x11_TIME5")))],
        );
        desktop.call_method(&name, &path, FREEDESKTOP, "Activate", vec![data], TIMEOUT).unwrap();
        let uris = Value::array(Type::String, vec![Value::str("file:///tmp/a.txt")]);
        let empty = Value::dict(Type::String, Type::Variant, Vec::new());
        desktop.call_method(&name, &path, FREEDESKTOP, "Open", vec![uris, empty], TIMEOUT).unwrap();
        let both = heard(2);
        assert_eq!(both.len(), 2);
        assert_eq!(both[0].activation_token.as_deref(), Some("x11_TIME5"));
        assert_eq!(both[1].args[1..], ["file:///tmp/a.txt".to_string()]);
        let xml = desktop
            .call_method(&name, &path, "org.freedesktop.DBus.Introspectable", "Introspect", Vec::new(), TIMEOUT)
            .unwrap();
        assert!(xml[0].as_str().is_some_and(|x| x.contains("dev.kompozr.Application")));
        desktop.call_method(&name, &path, "org.freedesktop.DBus.Peer", "Ping", Vec::new(), TIMEOUT).unwrap();
        assert!(desktop.call_method(&name, "/elsewhere", FREEDESKTOP, "Activate", Vec::new(), TIMEOUT).is_err());
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    kompoz_platform_sys::linux::dbus::testing::run_tests(&[(
        "a_single_instance_hears_later_launches",
        linux::a_single_instance_hears_later_launches,
    )]);
}
