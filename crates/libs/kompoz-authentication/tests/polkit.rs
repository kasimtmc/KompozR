//! The authentication prompt's Linux backend (polkit, through KompozR's own D-Bus client) on a D-Bus of the test's
//! own, where the test plays polkit's authority: an action that asks the user and one that wouldn't, what came of the
//! prompts, a prompt cancelled. One thread, in sequence.
//!
//! Without dbus-daemon they are skipped, unless `KOMPOZ_DBUS_REQUIRED=1` (CI) makes that a failure.

#[cfg(target_os = "linux")]
mod linux {
    use kompoz_platform_sys::linux::dbus::testing::{TIMEOUT, TestBus};
    use kompoz_platform_sys::linux::dbus::{MessageType, Type, Value};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, mpsc};
    use std::time::Duration;

    /// polkit's part, on a bus of the test's own: an action that asks the user and one that wouldn't; what came of the
    /// prompts in `results`' order (none: left up until it is cancelled).
    pub fn polkit_is_asked() {
        use kompoz_authentication::linux::{authenticate_at, availability_at};
        use kompoz_authentication::{
            AllowedAuthenticators, AuthenticationAnswer, AuthenticationAvailability, AuthenticationFailure,
            AuthenticationResult,
        };
        let Some(bus) = TestBus::start() else { return };
        let mut b = bus.connect();
        assert_eq!(b.request_name("org.freedesktop.PolicyKit1", 4).unwrap(), 1);
        let stop = Arc::new(AtomicBool::new(false));
        let (stopped, (asked, asks)) = (stop.clone(), mpsc::channel::<String>());
        let polkit = std::thread::spawn(move || {
            let details = |d: &[&str]| {
                let d = d.iter().map(|k| (Value::str(*k), Value::str("true"))).collect();
                Value::dict(Type::String, Type::String, d)
            };
            let result = |yes: bool, challenge: bool, d: &[&str]| {
                Value::Struct(vec![Value::Boolean(yes), Value::Boolean(challenge), details(d)])
            };
            let mut results = vec![
                Some(result(true, false, &[])),
                Some(result(false, false, &["polkit.dismissed"])),
                Some(result(false, false, &[])),
                Some(result(false, true, &[])),
                None,
            ]
            .into_iter();
            while !stopped.load(Ordering::SeqCst) {
                let Some(m) = b.read(Some(Duration::from_millis(20)), None).unwrap() else { continue };
                if m.kind != MessageType::MethodCall || b.answer_peer(&m).unwrap() {
                    continue;
                }
                match m.member.as_deref().unwrap() {
                    "EnumerateActions" => {
                        let action = |id: &str, active: u32| {
                            let mut a: Vec<Value> = [id, "", "", "", "", ""].map(Value::str).to_vec();
                            a.extend([Value::Uint32(0), Value::Uint32(0), Value::Uint32(active), details(&[])]);
                            Value::Struct(a)
                        };
                        let list = vec![action("test.asks", 1), action("test.allows", 5)];
                        b.reply(&m, vec![Value::array(list[0].type_of(), list)]).unwrap();
                    }
                    "CheckAuthorization" => {
                        // (its subject is the caller itself, the user may be asked)
                        let subject = m.arg(0).and_then(Value::fields).unwrap();
                        let name = subject[1].get("name").unwrap().unwrap_variants().as_str();
                        assert_eq!((subject[0].as_str(), name), (Some("system-bus-name"), m.sender.as_deref()));
                        assert_eq!(m.arg(3).and_then(Value::as_u32), Some(1));
                        let id = m.arg(4).and_then(Value::as_str).unwrap().to_string();
                        if let Some(r) = results.next().unwrap() {
                            b.reply(&m, vec![r]).unwrap();
                        }
                        asked.send(id).unwrap();
                    }
                    "CancelCheckAuthorization" => {
                        asked.send(format!("cancel {}", m.arg(0).and_then(Value::as_str).unwrap())).unwrap();
                        b.reply(&m, vec![]).unwrap();
                    }
                    _ => b.reply_error(&m, "org.freedesktop.DBus.Error.UnknownMethod", "no").unwrap(),
                }
            }
        });
        let any = AllowedAuthenticators::BiometricOrDeviceCredential;
        let available = |action: &str, allowed| {
            let (sent, told) = mpsc::channel();
            let answer = AuthenticationAnswer::new(AuthenticationAvailability::NotAvailable, move |a| {
                sent.send(a).unwrap();
            });
            availability_at(bus.address.clone(), action.into(), allowed, answer);
            told.recv_timeout(TIMEOUT).unwrap().is_available()
        };
        assert!(available("test.asks", any));
        assert!(!available("test.allows", any)); // (it wouldn't ask the user)
        assert!(!available("test.none", any));
        assert!(!available("test.asks", AllowedAuthenticators::Biometric));
        let prompt = |action: &str| {
            let (sent, told) = mpsc::channel();
            let failed = AuthenticationResult::failed(AuthenticationFailure::Error, "dropped");
            let answer = AuthenticationAnswer::new(failed, move |a| sent.send(a).unwrap());
            (authenticate_at(bus.address.clone(), action.into(), any, answer), told)
        };
        let reason = |r: AuthenticationResult| match r {
            AuthenticationResult::Failed { reason, .. } => reason,
            r => panic!("{r:?}"),
        };
        let result = |action: &str| prompt(action).1.recv_timeout(TIMEOUT).unwrap();
        assert_eq!(result("test.asks"), AuthenticationResult::Succeeded);
        assert_eq!(result("test.asks"), AuthenticationResult::Cancelled);
        assert_eq!(reason(result("test.asks")), AuthenticationFailure::NotRecognized);
        assert_eq!(reason(result("test.asks")), AuthenticationFailure::NotAvailable); // (no agent)
        assert_eq!(reason(result("test.allows")), AuthenticationFailure::NotAvailable);
        for _ in 0..4 {
            asks.recv_timeout(TIMEOUT).unwrap();
        }
        let (cancel, told) = prompt("test.asks");
        let id = asks.recv_timeout(TIMEOUT).unwrap();
        assert!(told.try_recv().is_err());
        cancel.unwrap()();
        assert_eq!(told.recv_timeout(TIMEOUT).unwrap(), AuthenticationResult::Cancelled);
        assert_eq!(asks.recv_timeout(TIMEOUT).unwrap(), format!("cancel {id}"));
        stop.store(true, Ordering::SeqCst);
        polkit.join().unwrap();
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    kompoz_platform_sys::linux::dbus::testing::run_tests(&[("polkit_is_asked", linux::polkit_is_asked)]);
}
