//! The privileged helper's Linux backend with stand-ins of the test's own: a `pkexec` script (which runs what it is
//! given as the user, or answers as pkexec does when the user says no or there is no agent) and a D-Bus of the test's
//! own where the test plays polkit's authority. Nothing of the system's polkit is asked or changed.
//!
//! Without dbus-daemon the bus part is skipped, unless `KOMPOZ_DBUS_REQUIRED=1` (CI) makes that a failure.

#[cfg(target_os = "linux")]
mod linux {
    use kompoz_platform_sys::linux::dbus::testing::TestBus;
    use kompoz_platform_sys::linux::dbus::{MessageType, Value};
    use kompoz_privileged::polkit::Polkit;
    use kompoz_privileged::{
        Authorization, PrivilegedBackend, PrivilegedError, PrivilegedFeature, check_privileged_authorization,
        helper_action_id, is_privileged_available, run_privileged, set_privileged_backend,
    };
    use std::future::Future;
    use std::path::{Path, PathBuf};
    use std::pin::pin;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::task::{Context, Poll, Wake, Waker};
    use std::time::Duration;

    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    fn block_on<T>(future: impl Future<Output = T>) -> T {
        let mut future = pin!(future);
        let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
        let mut cx = Context::from_waker(&waker);
        loop {
            if let Poll::Ready(v) = future.as_mut().poll(&mut cx) {
                return v;
            }
            std::thread::park_timeout(Duration::from_millis(50));
        }
    }

    /// The backend is the process's: the tests that set it take turns.
    static TURN: Mutex<()> = Mutex::new(());

    fn folder(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kompoz-privileged").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn script(path: &Path, text: &str) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(path, text).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// pkexec's stand-in: `$ANSWER` (a file) says what the user did — `yes` runs the program, `no` is 126, `none` 127.
    fn stub_pkexec(dir: &Path) -> PathBuf {
        let pkexec = dir.join("pkexec");
        let answer = dir.join("answer");
        script(
            &pkexec,
            &format!(
                "#!/bin/sh\ncase \"$(cat '{}')\" in\n  no) echo 'Error executing command as another user: Not authorized' >&2; exit 126;;\n  none) exit 127;;\nesac\nexec \"$@\"\n",
                answer.display()
            ),
        );
        pkexec
    }

    #[test]
    fn a_helper_runs_through_pkexec_and_its_answers_are_mapped() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let dir = folder("run");
        let pkexec = stub_pkexec(&dir);
        let helper = dir.join("helper");
        // (it reads its input, writes its arguments, and fails where it is told to)
        script(
            &helper,
            "#!/bin/sh\nread line\necho \"args: $* in: $line\"\necho oops >&2\n[ \"$1\" = fail ] && exit 3\nexit 0\n",
        );
        set_privileged_backend(Some(Arc::new(Polkit::at(&pkexec, "unix:path=/nonexistent"))));
        assert!(is_privileged_available(PrivilegedFeature::RunHelper));

        std::fs::write(dir.join("answer"), "yes").unwrap();
        let out = block_on(run_privileged(&helper, vec!["a b".into(), "c".into()], b"hello\n".to_vec())).unwrap();
        assert_eq!(out.exit_code, 0);
        assert_eq!(String::from_utf8(out.stdout).unwrap(), "args: a b c in: hello\n");
        assert_eq!(out.stderr, b"oops\n");
        let failed = block_on(run_privileged(&helper, vec!["fail".into()], Vec::new())).unwrap();
        assert_eq!(failed.exit_code, 3, "the helper's own code");

        std::fs::write(dir.join("answer"), "no").unwrap();
        assert_eq!(block_on(run_privileged(&helper, vec![], vec![])), Err(PrivilegedError::NotAuthorized));
        std::fs::write(dir.join("answer"), "none").unwrap();
        assert_eq!(block_on(run_privileged(&helper, vec![], vec![])), Err(PrivilegedError::NoAgent));

        assert!(matches!(
            block_on(run_privileged(dir.join("missing"), vec![], vec![])),
            Err(PrivilegedError::NotFound(_))
        ));
        assert!(matches!(block_on(run_privileged("relative", vec![], vec![])), Err(PrivilegedError::NotFound(_))));

        set_privileged_backend(None);
        assert!(!is_privileged_available(PrivilegedFeature::RunHelper));
        assert_eq!(block_on(run_privileged(&helper, vec![], vec![])), Err(PrivilegedError::Unsupported));
    }

    #[test]
    fn polkit_is_asked_whether_the_user_may() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let Some(bus) = TestBus::start() else { return };
        let mut b = bus.connect();
        assert_eq!(b.request_name("org.freedesktop.PolicyKit1", 4).unwrap(), 1);
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let polkit = std::thread::spawn(move || {
            let result = |yes: bool, challenge: bool| {
                Value::Struct(vec![
                    Value::Boolean(yes),
                    Value::Boolean(challenge),
                    Value::dict(
                        kompoz_platform_sys::linux::dbus::Type::String,
                        kompoz_platform_sys::linux::dbus::Type::String,
                        Vec::new(),
                    ),
                ])
            };
            while !stopped.load(Ordering::SeqCst) {
                let Some(m) = b.read(Some(Duration::from_millis(20)), None).unwrap() else { continue };
                if m.kind != MessageType::MethodCall || b.answer_peer(&m).unwrap() {
                    continue;
                }
                assert_eq!(m.member.as_deref(), Some("CheckAuthorization"));
                // (its subject is the caller itself)
                let subject = m.arg(0).and_then(Value::fields).unwrap();
                let name = subject[1].get("name").unwrap().unwrap_variants().as_str();
                assert_eq!((subject[0].as_str(), name), (Some("system-bus-name"), m.sender.as_deref()));
                let interactive = m.arg(3).and_then(Value::as_u32) == Some(1);
                let reply = match (m.arg(1).and_then(Value::as_str).unwrap(), interactive) {
                    ("test.allowed", _) => result(true, false),
                    ("test.asks", false) => result(false, true),
                    ("test.asks", true) => result(true, false),
                    ("test.no-agent", _) => result(false, true),
                    _ => result(false, false),
                };
                b.reply(&m, vec![reply]).unwrap();
            }
        });
        set_privileged_backend(Some(Arc::new(Polkit::at("/nonexistent/pkexec", bus.address.clone()))));
        let check = |action: &str, interactive| block_on(check_privileged_authorization(action, interactive));
        assert_eq!(check("test.allowed", false), Ok(Authorization::Authorized));
        assert_eq!(check("test.asks", false), Ok(Authorization::AuthenticationRequired));
        assert_eq!(check("test.asks", true), Ok(Authorization::Authorized));
        assert_eq!(check("test.denied", true), Ok(Authorization::NotAuthorized));
        assert_eq!(check("test.no-agent", true), Err(PrivilegedError::NoAgent));
        stop.store(true, Ordering::SeqCst);
        polkit.join().unwrap();
        // No polkit on the bus at all.
        assert_eq!(check("test.allowed", false), Err(PrivilegedError::NoAgent));
        set_privileged_backend(None);
    }

    #[test]
    fn the_backend_answers_as_a_trait_object() {
        let polkit: Arc<dyn PrivilegedBackend> = Arc::new(Polkit::at("/x", "unix:path=/nonexistent"));
        assert!(polkit.is_available(PrivilegedFeature::CheckAuthorization));
        assert!(matches!(polkit.check("a.b", false), Err(PrivilegedError::Failed(_))));
    }

    #[test]
    fn the_apps_policy_file_names_the_helpers_action() {
        // (the action id the library asks for is the one the package's policy file declares)
        kompoz_platform_sys::system::set_app_id(Some("dev.kompozr.Test_app"));
        let table = kompoz_api_index::json::parse(
            r#"{"id":"dev.kompozr.Test_app","linux":{"privileged_helpers":[{"name":"chown-helper","message":"Run it"}]}}"#,
        )
        .unwrap();
        let app = kompoz_api_index::manifest::App::read("test", &table).unwrap();
        assert_eq!(helper_action_id("chown-helper"), "dev.kompozr.test-app.chown-helper");
        let xml = app.polkit_policy("/usr").unwrap();
        assert!(xml.contains("<action id=\"dev.kompozr.test-app.chown-helper\">"), "{xml}");
        assert!(xml.contains(">/usr/libexec/dev.kompozr.Test_app/chown-helper</annotate>"), "{xml}");
        // (well formed where xmllint is on the machine; polkit's DTD not fetched)
        let dir = folder("policy");
        let file = dir.join("test.policy");
        std::fs::write(&file, &xml).unwrap();
        if let Ok(out) = std::process::Command::new("xmllint").args(["--noout", "--nonet"]).arg(&file).output() {
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        }
    }
}
