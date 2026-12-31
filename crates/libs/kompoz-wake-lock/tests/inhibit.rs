//! The wake lock's Linux backend (logind's sleep inhibitor, the desktop portal's Inhibit, through KompozR's own D-Bus
//! client) on a D-Bus of the test's own, where the test plays logind and the portal. Nothing of the machine's is
//! asked: the system's logind never sees these locks.
//!
//! Without dbus-daemon it is skipped, unless `KOMPOZ_DBUS_REQUIRED=1` (CI) makes that a failure.

#[cfg(target_os = "linux")]
mod linux {
    use kompoz_platform_sys::linux::dbus::testing::{TIMEOUT, TestBus, wait_for};
    use kompoz_platform_sys::linux::dbus::{Connection, MessageType, Value};
    use kompoz_wake_lock::linux::{
        INHIBIT, LOGIND, LOGIND_MANAGER, LOGIND_PATH, PORTAL, REQUEST, SUSPEND, SleepInhibitor,
    };
    use kompoz_wake_lock::{WakeLockBackend, WakeLockError, acquire_wake_lock, set_wake_lock_backend};
    use std::io::Read;
    use std::os::fd::AsFd;
    use std::os::unix::net::UnixStream;
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;

    /// logind as the test plays it: each Inhibit's arguments told, answered with one end of a socket pair whose
    /// other end is told (it reads the end of the file once every copy of the lock's end is closed).
    fn fake_logind(mut daemon: Connection, heard: mpsc::Sender<(Vec<String>, UnixStream)>) {
        daemon.request_name(LOGIND, 0).unwrap();
        std::thread::spawn(move || {
            while let Ok(Some(m)) = daemon.read(Some(Duration::from_secs(30)), None) {
                if m.kind != MessageType::MethodCall || m.member.as_deref() != Some("Inhibit") {
                    continue;
                }
                assert_eq!((m.path.as_deref(), m.interface.as_deref()), (Some(LOGIND_PATH), Some(LOGIND_MANAGER)));
                assert_eq!(m.signature(), "ssss");
                let args = m.body.iter().map(|v| v.as_str().unwrap().to_string()).collect();
                let (theirs, ours) = UnixStream::pair().unwrap();
                let reply =
                    kompoz_platform_sys::linux::dbus::Message::method_return(&m).with_body(vec![Value::UnixFd(0)]);
                daemon.send_with_fds(&reply, &[theirs.as_fd()]).unwrap();
                drop(theirs);
                if heard.send((args, ours)).is_err() {
                    return;
                }
            }
        });
    }

    /// Whether the lock's end of `ours` is closed everywhere (it reads the end of the file).
    fn released(ours: &mut UnixStream) -> bool {
        ours.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        let mut byte = [0u8; 1];
        matches!(ours.read(&mut byte), Ok(0))
    }

    /// logind's sleep inhibitor: "sleep", the app, the reason, "block"; held while the lock is, released by release
    /// or by the lock dropped; two locks two inhibitors.
    pub fn logind_inhibits_sleep() {
        let Some(bus) = TestBus::start() else { return };
        let (heard, hear) = mpsc::channel();
        fake_logind(bus.connect(), heard);
        let inhibitor = SleepInhibitor::at(Some(&bus.address), None, "Raf");
        assert!(inhibitor.is_available());
        set_wake_lock_backend(Some(Arc::new(inhibitor)));
        let copy = acquire_wake_lock("Copying 3 files").unwrap();
        let (args, mut copy_end) = hear.recv_timeout(TIMEOUT).unwrap();
        assert_eq!(args, ["sleep", "Raf", "Copying 3 files", "block"]);
        let pack = acquire_wake_lock("Packing").unwrap();
        let (args, mut pack_end) = hear.recv_timeout(TIMEOUT).unwrap();
        assert_eq!(args[2], "Packing");
        assert!(!released(&mut copy_end) && !released(&mut pack_end), "held");
        copy.release();
        assert!(!copy.is_held());
        assert!(wait_for(TIMEOUT, || released(&mut copy_end)), "released");
        assert!(!released(&mut pack_end), "the other still held");
        drop(pack);
        assert!(wait_for(TIMEOUT, || released(&mut pack_end)), "released as dropped");
        set_wake_lock_backend(None);
    }

    /// The portal's Inhibit where logind doesn't answer (a sandbox's case): the suspend flag and the reason asked,
    /// the request closed as the lock is released; neither there: an error that says both.
    pub fn the_portal_inhibits_suspend() {
        let Some(bus) = TestBus::start() else { return };
        let empty = TestBus::start().unwrap();
        let mut portal = bus.connect();
        portal.request_name(PORTAL, 0).unwrap();
        let closed = Arc::new(Mutex::new(Vec::<String>::new()));
        let (heard, hear) = mpsc::channel();
        let c = closed.clone();
        std::thread::spawn(move || {
            while let Ok(Some(m)) = portal.read(Some(Duration::from_secs(30)), None) {
                if m.kind != MessageType::MethodCall {
                    continue;
                }
                match (m.interface.as_deref(), m.member.as_deref()) {
                    (Some(INHIBIT), Some("Inhibit")) => {
                        assert_eq!(m.signature(), "sua{sv}");
                        let options = m.arg(2).unwrap();
                        let token = options.get("handle_token").unwrap().unwrap_variants().as_str().unwrap();
                        let reason = options.get("reason").unwrap().unwrap_variants().as_str().unwrap().to_string();
                        let sender = m.sender.clone().unwrap().trim_start_matches(':').replace('.', "_");
                        let path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
                        portal.reply(&m, vec![Value::path(&path)]).unwrap();
                        heard.send((m.arg(1).and_then(Value::as_u32).unwrap(), reason, path)).unwrap();
                    }
                    (Some(REQUEST), Some("Close")) => {
                        c.lock().unwrap().push(m.path.clone().unwrap());
                        portal.reply(&m, Vec::new()).unwrap();
                    }
                    _ => {}
                }
            }
        });
        // (logind looked for on a bus where it isn't: the portal next)
        set_wake_lock_backend(Some(Arc::new(SleepInhibitor::at(Some(&empty.address), Some(&bus.address), "Raf"))));
        let lock = acquire_wake_lock("Downloading").unwrap();
        let (flags, reason, path) = hear.recv_timeout(TIMEOUT).unwrap();
        assert_eq!((flags, reason.as_str()), (SUSPEND, "Downloading"));
        assert!(closed.lock().unwrap().is_empty());
        lock.release();
        assert!(wait_for(TIMEOUT, || closed.lock().unwrap().as_slice() == [path.clone()]), "the request closed");
        // (neither logind nor a portal)
        let none = SleepInhibitor::at(Some(&empty.address), Some(&empty.address), "Raf");
        match none.acquire("x") {
            Err(WakeLockError::Failed(why)) => {
                assert!(why.contains("logind") && why.contains("portal"), "{why}")
            }
            Err(other) => panic!("{other:?}"),
            Ok(_) => panic!("a lock with neither"),
        }
        let nothing = SleepInhibitor::at(None, None, "Raf");
        assert!(!nothing.is_available());
        assert_eq!(nothing.acquire("x").err(), Some(WakeLockError::Unsupported));
        set_wake_lock_backend(None);
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    kompoz_test_runner::run(&[
        ("logind_inhibits_sleep", linux::logind_inhibits_sleep),
        ("the_portal_inhibits_suspend", linux::the_portal_inhibits_suspend),
    ]);
}
