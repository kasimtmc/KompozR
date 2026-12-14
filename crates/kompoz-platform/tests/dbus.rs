//! Our D-Bus client and what is made of it, on a D-Bus of the tests' own (a dbus-daemon started for them on an
//! abstract socket: nothing of the desktop's is touched), as C++'s platform tests: connections (authentication,
//! calls, errors, timeouts, signals, serving), the settings portal (a fake one: ReadOne, an older portal's Read,
//! SettingChanged), the desktop services' events, and the AT-SPI bridge, where the tests play the AT-SPI registry,
//! the accessibility bus's launcher and a screen reader; the tray icons (StatusNotifierItem and dbusmenu) and the
//! notifications, where the tests play the tray's StatusNotifierWatcher, its host and the notifications' server;
//! the secret store, where the tests play the Secret Service (and the desktop's own is used where it runs unlocked:
//! a test-only secret kept and deleted).
//! One thread, in sequence.
//!
//! Without dbus-daemon they are skipped, unless `KOMPOZ_DBUS_REQUIRED=1` (CI) makes that a failure.

#[cfg(target_os = "linux")]
mod linux {
    use kompoz_foundation::prelude::*;
    use kompoz_graphics::{Color, IntSize, Rect, UnitExt};
    use kompoz_platform::app::{Event, TrayIcon, TrayImage, TrayMenuItem, WindowButton};
    use kompoz_platform::linux::atspi::{AtspiBridge, AtspiOptions, Request, Window};
    use kompoz_platform::linux::dbus::message::NO_REPLY_EXPECTED;
    use kompoz_platform::linux::dbus::{Connection, Error, MatchRule, Message, MessageType, Type, Value};
    use kompoz_platform::linux::desktop::{DesktopOptions, DesktopServices, Notify};
    use kompoz_platform::linux::file_chooser::{ChooserOptions, choose};
    use kompoz_platform::linux::portal::{DesktopSettings, PortalOptions};
    use kompoz_platform::linux::status_notifier::StatusNotifier;
    use kompoz_platform::linux::wallpaper::WallpaperOptions;
    use kompoz_runtime::*;
    use kompoz_ui::file_dialog::{FileDialogKind, FileDialogRequest, FileDialogResult, FileKitType};
    use kompoz_ui::input::{Key as UiKey, KeyModifiers};
    use kompoz_ui::platform_text_layout::{CharacterBounds, LineBounds, PlatformTextLayout};
    use kompoz_ui::semantics::{AccessibilityNode, LiveRegionMode, ProgressBarRangeInfo, Role, SemanticsAction};
    use kompoz_ui::window::{MenuItemKind, Notification, NotificationType, WindowId};
    use kompoz_ui::{KompozHost, Modifier};
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, mpsc};
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    const TIMEOUT: Duration = Duration::from_secs(5);

    /// A dbus-daemon of the tests' own, on an abstract socket, stopped (and its directory gone) when dropped.
    pub struct TestBus {
        child: Child,
        pub address: String,
        dir: PathBuf,
    }

    impl TestBus {
        /// One started; none without dbus-daemon (a failure with KOMPOZ_DBUS_REQUIRED=1).
        pub fn start() -> Option<TestBus> {
            static COUNT: AtomicUsize = AtomicUsize::new(0);
            let name = format!("kompoz-platform-tests-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::SeqCst));
            let address = format!("unix:abstract={name}");
            let dir = std::env::temp_dir().join(&name);
            std::fs::create_dir_all(&dir).unwrap();
            let config = dir.join("bus.conf");
            std::fs::write(
                &config,
                format!(
                    "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-BUS Bus Configuration 1.0//EN\" \
                     \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\n\
                     <busconfig><type>session</type><listen>{address}</listen><auth>EXTERNAL</auth>\
                     <policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/>\
                     <allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>\n"
                ),
            )
            .unwrap();
            let spawned = Command::new("dbus-daemon")
                .arg(format!("--config-file={}", config.display()))
                .args(["--nofork", "--nopidfile"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            match spawned {
                Ok(child) => Some(TestBus { child, address, dir }),
                Err(e) => {
                    let _ = std::fs::remove_dir_all(&dir);
                    if std::env::var_os("KOMPOZ_DBUS_REQUIRED").is_some_and(|v| v == "1") {
                        panic!("no dbus-daemon ({e}), and KOMPOZ_DBUS_REQUIRED=1");
                    }
                    println!("  (no dbus-daemon: skipped)");
                    None
                }
            }
        }

        /// A connection to it, once it listens.
        pub fn connect(&self) -> Connection {
            let start = Instant::now();
            loop {
                match Connection::open(&self.address) {
                    Ok(c) => return c,
                    Err(e) if start.elapsed() > TIMEOUT => panic!("the test bus doesn't answer: {e}"),
                    Err(_) => std::thread::sleep(Duration::from_millis(20)),
                }
            }
        }
    }

    impl Drop for TestBus {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// Until `done`, at most `timeout`; whether it was.
    fn wait_for(timeout: Duration, mut done: impl FnMut() -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if done() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        done()
    }

    fn counter() -> (Arc<AtomicUsize>, Notify) {
        let count = Arc::new(AtomicUsize::new(0));
        let c = count.clone();
        (
            count,
            Arc::new(move || {
                c.fetch_add(1, Ordering::SeqCst);
            }),
        )
    }

    // ---- The authentication prompt ----

    /// polkit's part, on a bus of the test's own: an action that asks the user and one that wouldn't; what came of the
    /// prompts in `results`' order (none: left up until it is cancelled).
    pub fn polkit_is_asked() {
        use kompoz_platform::linux::authentication::{authenticate_at, availability_at};
        use kompoz_ui::authentication::{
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

    // ---- The secret store ----

    /// What the fake Secret Service's next prompt does when it is shown.
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum PromptDoes {
        Complete,
        Dismiss,
        /// Stays up until it is dismissed.
        Wait,
    }

    struct FakeItem {
        path: String,
        attributes: Vec<(String, String)>,
        label: String,
        value: Vec<u8>,
    }

    /// What completing a prompt does: its result.
    type Completion = Box<dyn FnOnce(&mut SecretsState) -> Value + Send>;

    #[derive(Default)]
    struct SecretsState {
        /// The default collection, if there is one.
        collection: Option<String>,
        locked: bool,
        items: Vec<FakeItem>,
        prompts: std::collections::VecDeque<PromptDoes>,
        /// What it was asked: "prompt", "dismiss", "unlock", "create collection".
        heard: Vec<String>,
        next: usize,
    }

    /// A Secret Service of the test's on its bus: a default collection (made by a prompt where there is none), locked
    /// or not, its items, its prompts doing what `prompts` says.
    struct FakeSecrets {
        state: Arc<Mutex<SecretsState>>,
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    const SECRETS_ROOT: &str = "/org/freedesktop/secrets";
    const SECRETS_PROMPT: &str = "org.freedesktop.Secret.Prompt";

    fn object_paths(v: &[String]) -> Value {
        Value::array(Type::ObjectPath, v.iter().map(Value::path).collect())
    }

    fn completed(b: &mut Connection, path: &str, dismissed: bool, result: Value) {
        let signal = Message::signal(path, SECRETS_PROMPT, "Completed")
            .with_body(vec![Value::Boolean(dismissed), Value::variant(result)]);
        b.send(&signal).unwrap();
    }

    fn new_prompt(st: &mut SecretsState) -> String {
        st.next += 1;
        format!("{SECRETS_ROOT}/prompt/{}", st.next)
    }

    /// The fake's answer to `m` (its prompts not shown yet in `pending`).
    fn serve_secrets(
        b: &mut Connection,
        m: &Message,
        st: &mut SecretsState,
        pending: &mut HashMap<String, Completion>,
    ) {
        let path = m.path.clone().unwrap_or_default();
        match m.member.as_deref().unwrap() {
            "OpenSession" => {
                assert_eq!(m.arg(0).and_then(Value::as_str), Some("plain"));
                let reply = vec![Value::variant(Value::str("")), Value::path(format!("{SECRETS_ROOT}/session/1"))];
                b.reply(m, reply).unwrap();
            }
            "Close" => b.reply(m, vec![]).unwrap(),
            "ReadAlias" => {
                assert_eq!(m.arg(0).and_then(Value::as_str), Some("default"));
                let c = st.collection.clone().unwrap_or("/".into());
                b.reply(m, vec![Value::path(c)]).unwrap();
            }
            "CreateCollection" => {
                st.heard.push("create collection".into());
                let prompt = new_prompt(st);
                pending.insert(
                    prompt.clone(),
                    Box::new(|st| {
                        let c = format!("{SECRETS_ROOT}/collection/login");
                        st.collection = Some(c.clone());
                        Value::path(c)
                    }),
                );
                b.reply(m, vec![Value::path("/"), Value::path(prompt)]).unwrap();
            }
            "Get" => {
                assert_eq!(m.arg(1).and_then(Value::as_str), Some("Locked"));
                b.reply(m, vec![Value::variant(Value::Boolean(st.locked))]).unwrap();
            }
            "Unlock" => {
                st.heard.push("unlock".into());
                let objects: Vec<String> =
                    m.arg(0).and_then(Value::items).unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
                if !st.locked {
                    return b.reply(m, vec![object_paths(&objects), Value::path("/")]).unwrap();
                }
                let prompt = new_prompt(st);
                pending.insert(
                    prompt.clone(),
                    Box::new(move |st| {
                        st.locked = false;
                        object_paths(&objects)
                    }),
                );
                b.reply(m, vec![object_paths(&[]), Value::path(prompt)]).unwrap();
            }
            "SearchItems" => {
                let wanted = m.arg(0).unwrap();
                let matches = |i: &&FakeItem| {
                    wanted.items().unwrap().len() == i.attributes.len()
                        && i.attributes.iter().all(|(k, v)| wanted.get(k).and_then(Value::as_str) == Some(v))
                };
                let found: Vec<String> = st.items.iter().filter(matches).map(|i| i.path.clone()).collect();
                let (unlocked, locked) = if st.locked { (vec![], found) } else { (found, vec![]) };
                b.reply(m, vec![object_paths(&unlocked), object_paths(&locked)]).unwrap();
            }
            "CreateItem" => {
                if st.locked {
                    return b.reply_error(m, "org.freedesktop.Secret.Error.IsLocked", "locked").unwrap();
                }
                let properties = m.arg(0).unwrap();
                let label = properties.get("org.freedesktop.Secret.Item.Label").unwrap();
                let attributes = properties.get("org.freedesktop.Secret.Item.Attributes").unwrap();
                let attributes: Vec<(String, String)> = (attributes.unwrap_variants().items().unwrap().iter())
                    .filter_map(Value::entry)
                    .map(|(k, v)| (k.as_str().unwrap().to_string(), v.as_str().unwrap().to_string()))
                    .collect();
                let secret = m.arg(1).and_then(Value::fields).unwrap();
                assert_eq!(secret[0].as_str(), Some(&*format!("{SECRETS_ROOT}/session/1")));
                let value: Vec<u8> = secret[2].items().unwrap().iter().map(|v| v.as_u8().unwrap()).collect();
                assert_eq!(m.arg(2).and_then(Value::as_bool), Some(true)); // (replace)
                st.items.retain(|i| i.attributes != attributes);
                st.next += 1;
                let item = format!("{}/{}", st.collection.clone().unwrap(), st.next);
                let label = label.unwrap_variants().as_str().unwrap().to_string();
                st.items.push(FakeItem { path: item.clone(), attributes, label, value });
                b.reply(m, vec![Value::path(item), Value::path("/")]).unwrap();
            }
            "GetSecret" => {
                let session = m.arg(0).and_then(Value::as_str).unwrap().to_string();
                let item = st.items.iter().find(|i| i.path == path).unwrap();
                let value = Value::array(Type::Byte, item.value.iter().map(|v| Value::Byte(*v)).collect());
                let empty = Value::array(Type::Byte, vec![]);
                let secret = Value::Struct(vec![Value::path(session), empty, value, Value::str("x")]);
                b.reply(m, vec![secret]).unwrap();
            }
            "Delete" => {
                st.items.retain(|i| i.path != path);
                b.reply(m, vec![Value::path("/")]).unwrap();
            }
            "Prompt" => {
                st.heard.push("prompt".into());
                b.reply(m, vec![]).unwrap();
                let complete = pending.remove(&path).unwrap();
                match st.prompts.pop_front().unwrap_or(PromptDoes::Complete) {
                    PromptDoes::Complete => {
                        let result = complete(st);
                        completed(b, &path, false, result);
                    }
                    PromptDoes::Dismiss => completed(b, &path, true, Value::str("")),
                    PromptDoes::Wait => {}
                }
            }
            "Dismiss" => {
                st.heard.push("dismiss".into());
                b.reply(m, vec![]).unwrap();
                completed(b, &path, true, Value::str(""));
            }
            other => panic!("the Secret Service was asked {other}"),
        }
    }

    impl FakeSecrets {
        fn start(bus: &TestBus) -> FakeSecrets {
            let mut b = bus.connect();
            assert_eq!(b.request_name("org.freedesktop.secrets", 4).unwrap(), 1);
            let state = Arc::new(Mutex::new(SecretsState::default()));
            let stop = Arc::new(AtomicBool::new(false));
            let (s, stopped) = (state.clone(), stop.clone());
            let thread = std::thread::spawn(move || {
                let mut pending = HashMap::new();
                while !stopped.load(Ordering::SeqCst) {
                    let Some(m) = b.read(Some(Duration::from_millis(20)), None).unwrap() else { continue };
                    if m.kind != MessageType::MethodCall || b.answer_peer(&m).unwrap() {
                        continue;
                    }
                    serve_secrets(&mut b, &m, &mut s.lock().unwrap(), &mut pending);
                }
            });
            FakeSecrets { state, stop, thread: Some(thread) }
        }

        fn with<R>(&self, f: impl FnOnce(&mut SecretsState) -> R) -> R {
            f(&mut self.state.lock().unwrap())
        }
    }

    impl Drop for FakeSecrets {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    /// The Secret Service backend against a fake one: no service, a default collection made by a prompt, items kept,
    /// replaced, read and deleted, a locked collection unlocked by a prompt (completed, dismissed, refused without
    /// prompts, taken away by a cancelled operation).
    pub fn secret_service_keeps_secrets() {
        use kompoz_platform::linux::secret_service::{SCHEMA, SecretService};
        use kompoz_ui::secret_store::{SecretBackend, SecretCancel, SecretStoreError};
        let Some(bus) = TestBus::start() else { return };
        drop(bus.connect()); // (once it listens)
        let service = SecretService::at(bus.address.clone());
        let none = SecretCancel::new();
        // (nobody on the bus has the name; no bus at all)
        assert!(service.get("app", "token", &none).unwrap_err().is_unavailable());
        let nowhere = SecretService::at("unix:abstract=kompoz-no-such-bus");
        assert!(nowhere.get("app", "k", &none).unwrap_err().is_unavailable());

        let fake = FakeSecrets::start(&bus);
        assert_eq!(service.get("app", "token", &none), Ok(None));
        // (no default collection: made, the service's prompt completed)
        service.set("app", "token", b"s3cret", &none).unwrap();
        assert_eq!(fake.with(|s| s.heard.clone()), ["create collection", "prompt"]);
        fake.with(|s| {
            let item = &s.items[0];
            assert_eq!(item.label, "app: token");
            let mut a = item.attributes.clone();
            a.sort();
            let want = [("key", "token"), ("service", "app"), ("xdg:schema", SCHEMA)];
            assert_eq!(a, want.map(|(k, v)| (k.to_string(), v.to_string())));
        });
        assert_eq!(service.get("app", "token", &none), Ok(Some(b"s3cret".to_vec())));
        assert_eq!(service.get("other app", "token", &none), Ok(None));
        // (replaced, not added)
        service.set("app", "token", b"new", &none).unwrap();
        service.set("app", "second", b"2", &none).unwrap();
        assert_eq!(fake.with(|s| s.items.len()), 2);
        assert_eq!(service.get("app", "token", &none), Ok(Some(b"new".to_vec())));

        // (locked: unlocked by its prompt, read; locked again, the prompt dismissed; without prompts: locked)
        fake.with(|s| {
            s.locked = true;
            s.heard.clear();
        });
        assert_eq!(service.get("app", "token", &none), Ok(Some(b"new".to_vec())));
        assert_eq!(fake.with(|s| s.heard.clone()), ["unlock", "prompt"]);
        fake.with(|s| {
            s.locked = true;
            s.prompts.extend([PromptDoes::Dismiss, PromptDoes::Dismiss]);
        });
        assert_eq!(service.get("app", "token", &none), Err(SecretStoreError::UserCanceled));
        assert_eq!(service.set("app", "token", b"x", &none), Err(SecretStoreError::UserCanceled));
        let quiet = SecretService::at(bus.address.clone()).without_prompts();
        assert_eq!(quiet.get("app", "token", &none), Err(SecretStoreError::Locked));
        assert_eq!(quiet.set("app", "token", b"x", &none), Err(SecretStoreError::Locked));

        // (a prompt left up: the operation cancelled dismisses it)
        fake.with(|s| {
            s.prompts.push_back(PromptDoes::Wait);
            s.heard.clear();
        });
        let cancel = SecretCancel::new();
        let (token, address) = (cancel.clone(), bus.address.clone());
        let waiting = std::thread::spawn(move || SecretService::at(address).get("app", "token", &token));
        assert!(wait_for(TIMEOUT, || fake.with(|s| s.heard.iter().any(|h| h == "prompt"))));
        cancel.cancel();
        assert_eq!(waiting.join().unwrap(), Err(SecretStoreError::UserCanceled));
        assert!(wait_for(TIMEOUT, || fake.with(|s| s.heard.iter().any(|h| h == "dismiss"))));

        // (deleted, unlocked first; then there is none)
        assert_eq!(service.delete("app", "token", &none), Ok(true));
        assert_eq!(service.delete("app", "token", &none), Ok(false));
        assert_eq!(service.get("app", "token", &none), Ok(None));
        assert_eq!(service.get("app", "second", &none), Ok(Some(b"2".to_vec())));
        drop(fake);
    }

    /// The desktop's own Secret Service, if one runs and its default collection is unlocked (never a prompt, never
    /// the user's own items): a secret of a test-only service kept, read and deleted.
    pub fn the_desktops_secret_service() {
        use kompoz_platform::linux::secret_service::SecretService;
        use kompoz_ui::secret_store::{SecretBackend, SecretCancel, SecretStoreError};
        if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() {
            println!("  (no session bus: skipped)");
            return;
        }
        let service = SecretService::session().without_prompts();
        let (app, none) = ("dev.kompozr.test.secret-store", SecretCancel::new());
        let key = format!("probe-{}", std::process::id());
        match service.set(app, &key, b"kompoz", &none) {
            Ok(()) => {}
            Err(e @ (SecretStoreError::Unavailable(_) | SecretStoreError::Locked)) => {
                println!("  (the desktop's Secret Service: {e}: skipped)");
                return;
            }
            Err(e) => panic!("{e}"),
        }
        let read = service.get(app, &key, &none);
        let deleted = service.delete(app, &key, &none);
        assert_eq!(read, Ok(Some(b"kompoz".to_vec())));
        assert_eq!(deleted, Ok(true));
        assert_eq!(service.get(app, &key, &none), Ok(None));
    }

    // ---- Haptics ----

    /// feedbackd's part: a pattern's steps and its end asked of it as the app; a bus without it has no haptics.
    /// (stage 19) A single instance on the bus: the first launch owns the app's id and hears a later one's command
    /// line, the desktop's `Activate` and `Open` (their tokens), and answers `Introspect` and `Ping`; the later launch
    /// is handed over.
    pub fn a_single_instance_hears_later_launches() {
        use kompoz_platform::single_instance::linux::{FREEDESKTOP, bus_name, claim_on, object_path};
        use kompoz_platform::single_instance::{Claim, take};
        use kompoz_ui::single_instance::SecondInstance;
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

    pub fn feedbackd_vibrates() {
        use kompoz_platform::linux::haptics::FeedbackdHaptics;
        use kompoz_ui::haptics::{HapticEffect, HapticStretch, PlatformHaptics};
        let Some(bus) = TestBus::start() else { return };
        let mut daemon = bus.connect();
        let haptics = || FeedbackdHaptics::new(Some(bus.address.clone()), "dev.kompozr.test".into());
        assert!(!haptics().capabilities().has_vibrator);
        assert!(!haptics().perform(HapticEffect::Selection, 1.0));
        daemon.request_name("org.sigxcpu.Feedback", 0).unwrap();
        let (heard, hear) = mpsc::channel();
        let side = std::thread::spawn(move || {
            while let Ok(Some(m)) = daemon.read(Some(TIMEOUT), None) {
                match m.member.as_deref() {
                    Some("Introspect") => {
                        let xml = "<node><interface name=\"org.sigxcpu.Feedback.Haptic\"/></node>";
                        daemon.reply(&m, vec![Value::str(xml)]).unwrap();
                    }
                    Some("Vibrate") => {
                        daemon.reply(&m, vec![Value::Boolean(true)]).unwrap();
                        assert_eq!(
                            (m.path.as_deref(), m.signature().as_str()),
                            (Some("/org/sigxcpu/Feedback"), "sa(du)")
                        );
                        let steps = m.arg(1).and_then(Value::items).unwrap().iter().filter_map(Value::fields);
                        let steps: Vec<_> = steps.map(|s| (s[0].as_f64().unwrap(), s[1].as_u32().unwrap())).collect();
                        let last = steps.is_empty();
                        heard.send((m.arg(0).and_then(Value::as_str).unwrap().to_string(), steps)).unwrap();
                        if last {
                            return;
                        }
                    }
                    _ => {}
                }
            }
        });
        let haptics = haptics();
        assert!(haptics.capabilities().has_vibrator && haptics.capabilities().has_amplitude_control);
        let success = haptics.prepare(&HapticStretch::new(HapticEffect::Success.pattern(1.0)));
        assert!((success.play)());
        let app = "dev.kompozr.test".to_string();
        assert_eq!(hear.recv_timeout(TIMEOUT).unwrap(), (app.clone(), vec![(0.6, 18), (0.0, 112), (1.0, 16)]));
        haptics.cancel();
        assert_eq!(hear.recv_timeout(TIMEOUT).unwrap(), (app, vec![]));
        side.join().unwrap();
    }

    /// (stage 19) "Show in folder": the file manager's ShowItems on the bus (the tests play the file manager), its
    /// URIs percent-encoded; without one, the folder opened by the opener (a test's script in place of xdg-open: no
    /// file manager of the desktop's is touched), whose exit says whether it did.
    pub fn the_file_manager_shows_items() {
        use kompoz_platform::linux::shell::DesktopShell;
        use kompoz_ui::shell::ShellError;
        let Some(bus) = TestBus::start() else { return };
        drop(bus.connect()); // (once it listens)
        let dir = std::env::temp_dir().join(format!("kompoz-shell-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Görüntü 1.png");
        std::fs::write(&file, b"x").unwrap();
        let opened = dir.join("opened.txt");
        // (the opener: `sh -c <script> sh x <what it opens>`, which writes it down and ends with `code`)
        let shell = |code: &str| {
            let script = format!("printf '%s' \"$2\" > '{}'; exit {code}", opened.display());
            DesktopShell::at(bus.address.clone(), &["sh", "-c", script.as_str(), "sh", "x"])
        };
        // No file manager on the bus: the folder opened.
        assert_eq!(shell("0").show_items(std::slice::from_ref(&file)), Ok(()));
        assert_eq!(std::fs::read_to_string(&opened).unwrap(), dir.display().to_string());
        assert!(matches!(shell("3").show_items(std::slice::from_ref(&file)), Err(ShellError::NoHandler(_))));
        assert!(matches!(shell("1").open("https://example.org"), Err(ShellError::Failed(_))));
        assert_eq!(shell("0").open("https://example.org"), Ok(()));
        assert_eq!(std::fs::read_to_string(&opened).unwrap(), "https://example.org");
        let nothing = DesktopShell::at(bus.address.clone(), &["kompoz-no-such-opener"]);
        assert!(matches!(nothing.open("https://example.org"), Err(ShellError::NoHandler(_))));
        // The file manager on the bus: asked to show them, selected.
        let mut manager = bus.connect();
        assert_eq!(manager.request_name("org.freedesktop.FileManager1", 4).unwrap(), 1);
        let (heard, hear) = mpsc::channel();
        let side = std::thread::spawn(move || {
            while let Ok(Some(m)) = manager.read(Some(TIMEOUT), None) {
                if m.kind != MessageType::MethodCall || manager.answer_peer(&m).unwrap() {
                    continue;
                }
                if m.member.as_deref() == Some("ShowItems") {
                    manager.reply(&m, vec![]).unwrap();
                    let uris: Vec<String> = m
                        .arg(0)
                        .and_then(Value::items)
                        .unwrap()
                        .iter()
                        .filter_map(Value::as_str)
                        .map(String::from)
                        .collect();
                    heard.send((m.path.clone(), m.interface.clone(), m.signature(), uris)).unwrap();
                    return;
                }
            }
        });
        std::fs::remove_file(&opened).unwrap();
        let other = dir.join("b.txt");
        std::fs::write(&other, b"y").unwrap();
        assert_eq!(shell("0").show_items(&[file.clone(), other.clone()]), Ok(()));
        let (path, interface, signature, uris) = hear.recv_timeout(TIMEOUT).unwrap();
        assert_eq!(path.as_deref(), Some("/org/freedesktop/FileManager1"));
        assert_eq!(interface.as_deref(), Some("org.freedesktop.FileManager1"));
        assert_eq!(signature, "ass");
        let base = kompoz_ui::clipboard::file_uri(&dir.to_string_lossy());
        assert_eq!(uris, [format!("{base}/G%C3%B6r%C3%BCnt%C3%BC%201.png"), format!("{base}/b.txt")]);
        assert!(!opened.exists(), "the opener wasn't run");
        side.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- The app's own notifications (stage 19) ----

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
        use kompoz_platform::linux::notifications::{DesktopNotifications, Way};
        use kompoz_ui::notifications::{NotificationAction, NotificationActionEvent, PlatformNotifications};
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

    fn lock_send<T>(to: &Mutex<mpsc::Sender<T>>, value: T) {
        let _ = to.lock().unwrap().send(value);
    }

    // ---- The tray ----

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
        };
        let mut open = item(MenuItemKind::Item, "Open", vec![]);
        open.mnemonic = Some('O');
        open.shortcut = Some((KeyModifiers::Ctrl, kompoz_platform::app::key_name(UiKey::Q)));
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
        let (woken, notify) = counter();
        let tray = StatusNotifier::new("KompozR test", notify, Some(bus.address.clone()));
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
            actions.extend(tray.take_actions());
            actions.len() >= 4
        }));
        assert!(woken.load(Ordering::SeqCst) > 0, "the platform's loop woken");
        assert_eq!(
            actions,
            [
                Event::TrayMenuItem { tray: 7, path: vec![0] },
                Event::TrayMenuItem { tray: 7, path: vec![3, 0] },
                Event::TrayAction { tray: 7, at: None },
                Event::TrayAction { tray: 7, at: Some(kompoz_graphics::IntOffset { x: 1800, y: 1060 }) },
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
            clicked.extend(tray.take_actions());
            !clicked.is_empty()
        }));
        std::thread::sleep(Duration::from_millis(300));
        clicked.extend(tray.take_actions());
        assert_eq!(clicked, [Event::TrayAction { tray: 7, at: None }]);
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

    /// What the global menu's registrar heard: windows registered (their X11 ids, their menus' paths, the sender),
    /// unregistered.
    #[derive(Debug, PartialEq)]
    enum Registrar {
        Registered(u32, String, String),
        Unregistered(u32),
    }

    /// A `com.canonical.AppMenu.Registrar` (KDE's, Unity's) on a connection of the test's own until `stop`.
    fn registrar_side(address: String, stop: Arc<AtomicBool>, heard: mpsc::Sender<Registrar>) -> JoinHandle<()> {
        std::thread::spawn(move || {
            let mut b = Connection::open(&address).unwrap();
            assert_eq!(b.request_name("com.canonical.AppMenu.Registrar", 4).unwrap(), 1);
            while !stop.load(Ordering::SeqCst) {
                let Some(m) = b.read(Some(Duration::from_millis(50)), None).unwrap() else { continue };
                if m.kind != MessageType::MethodCall || b.answer_peer(&m).unwrap() {
                    continue;
                }
                let xid = m.arg(0).and_then(Value::as_u32).unwrap_or(0);
                match m.member.as_deref().unwrap() {
                    "RegisterWindow" => {
                        let path = match m.arg(1) {
                            Some(Value::ObjectPath(p)) => p.clone(),
                            _ => String::new(),
                        };
                        heard.send(Registrar::Registered(xid, path, m.sender.clone().unwrap_or_default())).unwrap();
                        b.reply(&m, vec![]).unwrap();
                    }
                    "UnregisterWindow" => {
                        heard.send(Registrar::Unregistered(xid)).unwrap();
                        let _ = b.reply(&m, vec![]);
                    }
                    _ => b.reply_error(&m, "org.freedesktop.DBus.Error.UnknownMethod", "no").unwrap(),
                }
            }
        })
    }

    /// A window's menu bar on the desktop's global menu (KDE's): none without a registrar (KompozR draws it); the
    /// registrar coming told (the windows show theirs again); the window registered by its X11 id with its menu's
    /// path; the menu read through dbusmenu as the global menu reads it (its mnemonics, its shortcut, a checkbox, a
    /// submenu); a click told by where it is; a change signalled; the menu gone, the window unregistered; the
    /// registrar gone, told.
    pub fn window_menus_on_a_global_menu() {
        let Some(bus) = TestBus::start() else { return };
        drop(bus.connect()); // (the bus listening)
        let (_, notify) = counter();
        let tray = StatusNotifier::new("KompozR test", notify, Some(bus.address.clone()));
        assert!(wait_for(TIMEOUT, || tray.bus_name().is_some()), "connected");
        assert!(!tray.global_menu(), "no registrar yet");
        let (heard, hear) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let side = registrar_side(bus.address.clone(), stop.clone(), heard);
        assert!(wait_for(TIMEOUT, || tray.global_menu()), "the registrar seen");
        assert_eq!(tray.take_actions(), [Event::MenuBarHostChanged]);
        // The window's menus: registered by its X11 window.
        let menus = tray_icon("").menu;
        tray.set_window_menu(5, Some(&menus), Some(0x2a00007));
        let Ok(Registrar::Registered(xid, path, sender)) = hear.recv_timeout(TIMEOUT) else { panic!("not registered") };
        assert_eq!((xid, path.as_str()), (0x2a00007, "/WindowMenu/5"));
        assert_eq!(Some(sender.clone()), tray.bus_name());
        // Read as the global menu reads it.
        let mut host = bus.connect();
        host.add_match(&MatchRule::signal().sender(&sender)).unwrap();
        let menu = "com.canonical.dbusmenu";
        let layout_of = |host: &mut Connection| {
            let args = vec![Value::Int32(0), Value::Int32(-1), Value::array(Type::String, vec![])];
            host.call_method(&sender, &path, menu, "GetLayout", args, TIMEOUT).unwrap()
        };
        let layout = layout_of(&mut host);
        assert_eq!(layout[0].as_u32(), Some(1));
        let [_, _, children] = layout[1].fields().unwrap() else { panic!() };
        let children: Vec<Value> = children.items().unwrap().iter().map(|c| c.unwrap_variants().clone()).collect();
        let label = |c: &Value| c.fields().unwrap()[1].get("label").map(|v| v.unwrap_variants().clone());
        assert_eq!(label(&children[0]), Some(Value::str("_Open")));
        let version = host.get_property(&sender, &path, menu, "Version", TIMEOUT).unwrap();
        assert_eq!(version.unwrap_variants().as_u32(), Some(3));
        // A click on the submenu's item: told by its path; a submenu's own click nothing.
        let sub = children[3].fields().unwrap()[2].items().unwrap()[0].unwrap_variants().clone();
        let event = |host: &mut Connection, id: i32| {
            let args = vec![Value::Int32(id), Value::str("clicked"), Value::variant(Value::Int32(0)), Value::Uint32(0)];
            host.call_method(&sender, &path, menu, "Event", args, TIMEOUT).unwrap();
        };
        event(&mut host, children[3].fields().unwrap()[0].as_i32().unwrap());
        event(&mut host, sub.fields().unwrap()[0].as_i32().unwrap());
        let mut actions = Vec::new();
        assert!(wait_for(TIMEOUT, || {
            actions.extend(tray.take_actions());
            !actions.is_empty()
        }));
        std::thread::sleep(Duration::from_millis(100));
        actions.extend(tray.take_actions());
        assert_eq!(actions, [Event::MenuBarItem { window: WindowId(5), path: vec![3, 0] }]);
        // A change: signalled, not registered again.
        let mut changed = tray_icon("").menu;
        changed[1].kind = MenuItemKind::Checkbox { checked: false };
        tray.set_window_menu(5, Some(&changed), Some(0x2a00007));
        let mut signals = Vec::new();
        assert!(
            wait_for(TIMEOUT, || {
                while let Ok(Some(m)) = host.read(Some(Duration::from_millis(10)), None) {
                    if m.kind == MessageType::Signal {
                        signals.push(m.member.clone().unwrap_or_default());
                    }
                }
                signals.iter().any(|s| s == "LayoutUpdated")
            }),
            "{signals:?}"
        );
        assert_eq!(layout_of(&mut host)[0].as_u32(), Some(2));
        assert!(hear.recv_timeout(Duration::from_millis(200)).is_err(), "not registered again");
        // Gone: unregistered, no more there.
        tray.set_window_menu(5, None, None);
        assert_eq!(hear.recv_timeout(TIMEOUT).ok(), Some(Registrar::Unregistered(0x2a00007)));
        let args = vec![Value::Int32(0), Value::Int32(-1), Value::array(Type::String, vec![])];
        assert!(host.call_method(&sender, &path, menu, "GetLayout", args, TIMEOUT).is_err());
        // The registrar gone: told, no global menu.
        stop.store(true, Ordering::SeqCst);
        side.join().unwrap();
        assert!(wait_for(TIMEOUT, || !tray.global_menu()), "the registrar's going seen");
        assert_eq!(tray.take_actions(), [Event::MenuBarHostChanged]);
        drop(tray);
    }

    // ---- The client ----

    pub fn connections_call_serve_and_hear() {
        let Some(bus) = TestBus::start() else { return };
        let mut a = bus.connect();
        assert!(a.unique_name().starts_with(":1."), "{}", a.unique_name());
        let address = bus.address.clone();
        let (ready, is_ready) = mpsc::channel();
        let server = std::thread::spawn(move || {
            let mut b = Connection::open(&address).unwrap();
            assert_eq!(b.request_name("org.kompoz.Test", 4).unwrap(), 1); // (its primary owner)
            ready.send(b.unique_name().to_string()).unwrap();
            let mut quiet_calls = 0;
            while let Some(m) = b.read(Some(TIMEOUT), None).unwrap() {
                if m.kind != MessageType::MethodCall || b.answer_peer(&m).unwrap() {
                    continue;
                }
                match m.member.as_deref().unwrap() {
                    "Echo" => b.reply(&m, m.body.clone()).unwrap(),
                    "Fail" => b.reply_error(&m, "org.kompoz.Error.Failed", "as asked").unwrap(),
                    "Slow" => {
                        std::thread::sleep(Duration::from_millis(300));
                        b.reply(&m, vec![]).unwrap();
                    }
                    "Signal" => {
                        for which in ["other", "mine"] {
                            let s = Message::signal("/org/kompoz/Test", "org.kompoz.Test", "Changed")
                                .with_body(vec![Value::str(which), Value::Uint32(7)]);
                            b.send(&s).unwrap();
                        }
                        b.reply(&m, vec![]).unwrap();
                    }
                    "Quiet" => {
                        assert!(m.no_reply());
                        quiet_calls += 1;
                        b.reply(&m, vec![]).unwrap(); // (not sent: it wants none)
                    }
                    "Quit" => {
                        b.reply(&m, vec![Value::Uint32(quiet_calls)]).unwrap();
                        return;
                    }
                    _ => b.reply_error(&m, "org.freedesktop.DBus.Error.UnknownMethod", "no").unwrap(),
                }
            }
        });
        let b_name = is_ready.recv_timeout(TIMEOUT).unwrap();
        let call = |member: &str| {
            Message::method_call(Some("org.kompoz.Test"), "/org/kompoz/Test", Some("org.kompoz.Test"), member)
        };

        // Every kind of value through the bus and back, a big array among them (read in several pieces).
        let values = vec![
            Value::Byte(1),
            Value::Boolean(true),
            Value::Int16(-3),
            Value::Uint16(3),
            Value::Int32(-70000),
            Value::Uint32(70000),
            Value::Int64(-1 << 50),
            Value::Uint64(1 << 63),
            Value::Double(0.1),
            Value::str("Görüntü"),
            Value::path("/org/kompoz/a_b"),
            Value::Signature("a{sv}(so)".into()),
            Value::variant(Value::Struct(vec![Value::Double(1.0), Value::Double(0.5), Value::Double(0.0)])),
            Value::dict(
                Type::String,
                Type::Variant,
                vec![(Value::str("k"), Value::variant(Value::array(Type::Int64, vec![Value::Int64(5)])))],
            ),
            Value::array(Type::Byte, (0..200_000u32).map(|i| Value::Byte(i as u8)).collect()),
        ];
        let reply = a.call(call("Echo").with_body(values.clone()), TIMEOUT).unwrap();
        assert_eq!(reply.body, values);
        assert_eq!(reply.sender.as_deref(), Some(b_name.as_str()));
        // Errors, by their name.
        match a.call(call("Fail"), TIMEOUT) {
            Err(Error::Remote { name, message }) => {
                assert_eq!((name.as_str(), message.as_str()), ("org.kompoz.Error.Failed", "as asked"))
            }
            other => panic!("{other:?}"),
        }
        let nobody = Message::method_call(Some("org.kompoz.Nobody"), "/", None, "Hm");
        assert_eq!(
            a.call(nobody, TIMEOUT).unwrap_err().remote_name(),
            Some("org.freedesktop.DBus.Error.ServiceUnknown")
        );
        // No reply in time; the late one doesn't stand for the next call's.
        let start = Instant::now();
        assert!(matches!(a.call(call("Slow"), Duration::from_millis(50)), Err(Error::Timeout)));
        assert!(start.elapsed() < Duration::from_millis(250));
        assert!(a.call(call("Echo").with_body(vec![Value::Int32(9)]), TIMEOUT).unwrap().body == vec![Value::Int32(9)]);
        // Peer's methods, answered by every connection.
        let ping = Message::method_call(Some(&b_name), "/", Some("org.freedesktop.DBus.Peer"), "Ping");
        assert!(a.call(ping, TIMEOUT).is_ok());
        // Signals as the match rule says (its arg0: one of the two).
        a.add_match(&MatchRule::signal().interface("org.kompoz.Test").member("Changed").arg(0, "mine")).unwrap();
        a.call(call("Signal"), TIMEOUT).unwrap();
        let mut heard = Vec::new();
        while let Some(m) = a.read(Some(Duration::from_millis(300)), None).unwrap() {
            if m.is_signal("org.kompoz.Test", "Changed") {
                heard.push(m.body.clone());
            }
        }
        assert_eq!(heard, vec![vec![Value::str("mine"), Value::Uint32(7)]]);
        // Calls that want no reply get none.
        a.send(&call("Quiet").with_flags(NO_REPLY_EXPECTED)).unwrap();
        a.send(&call("Quiet").with_flags(NO_REPLY_EXPECTED)).unwrap();
        assert_eq!(a.call(call("Quit"), TIMEOUT).unwrap().body, vec![Value::Uint32(2)]);
        server.join().unwrap();
        // A wake ends a wait for messages.
        let wake = kompoz_platform::linux::sys::eventfd().unwrap();
        kompoz_platform::linux::sys::eventfd_write(std::os::fd::AsFd::as_fd(&wake), 1).unwrap();
        let start = Instant::now();
        while a.read(Some(TIMEOUT), Some(std::os::fd::AsFd::as_fd(&wake))).unwrap().is_some() {}
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    pub fn connections_fail_as_they_should() {
        assert!(matches!(Connection::open("unix:abstract=kompoz-no-such-bus-here"), Err(Error::NoAddress(_))));
        assert!(matches!(Connection::open("tcp:host=localhost,port=1"), Err(Error::NoAddress(_))));
        // A server that refuses the credentials.
        let name = format!("kompoz-refusing-{}", std::process::id());
        let address = std::os::unix::net::SocketAddr::from_abstract_name(name.as_bytes()).unwrap();
        let listener = std::os::unix::net::UnixListener::bind_addr(&address).unwrap();
        let server = std::thread::spawn(move || {
            use std::io::{Read, Write};
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 256];
            let mut got = Vec::new();
            while !got.ends_with(b"\r\n") {
                let n = s.read(&mut buf).unwrap();
                got.extend_from_slice(&buf[..n]);
            }
            s.write_all(b"REJECTED EXTERNAL\r\n").unwrap();
            String::from_utf8_lossy(&got).into_owned()
        });
        use std::os::linux::net::SocketAddrExt;
        let result = Connection::open(&format!("unix:abstract={name}"));
        assert!(matches!(result, Err(Error::Auth(_))), "{:?}", result.err());
        let uid = std::fs::metadata("/proc/self").map(|m| std::os::unix::fs::MetadataExt::uid(&m)).unwrap();
        let hex: String = uid.to_string().bytes().map(|b| format!("{b:02x}")).collect();
        assert_eq!(server.join().unwrap(), format!("\0AUTH EXTERNAL {hex}\r\n"));
    }

    // ---- The settings portal ----

    /// A portal of the tests' own: `org.freedesktop.portal.Desktop`'s Settings, with ReadOne or (an older one)
    /// only Read, its values changed with SettingChanged.
    struct FakePortal {
        values: Arc<Mutex<HashMap<(String, String), Value>>>,
        signals: mpsc::Sender<Message>,
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl FakePortal {
        fn start(bus: &TestBus, read_one: bool, values: &[(&str, &str, Value)]) -> FakePortal {
            let values: HashMap<_, _> =
                values.iter().map(|(n, k, v)| ((n.to_string(), k.to_string()), v.clone())).collect();
            let values = Arc::new(Mutex::new(values));
            let stop = Arc::new(AtomicBool::new(false));
            let (signals, to_send) = mpsc::channel::<Message>();
            let (ready, is_ready) = mpsc::channel();
            let mut c = bus.connect();
            let (their_values, their_stop) = (values.clone(), stop.clone());
            let thread = std::thread::spawn(move || {
                assert_eq!(c.request_name("org.freedesktop.portal.Desktop", 4).unwrap(), 1);
                ready.send(()).unwrap();
                while !their_stop.load(Ordering::SeqCst) {
                    while let Ok(s) = to_send.try_recv() {
                        c.send(&s).unwrap();
                    }
                    let Some(m) = c.read(Some(Duration::from_millis(10)), None).unwrap() else { continue };
                    if m.kind != MessageType::MethodCall {
                        continue;
                    }
                    let member = m.member.clone().unwrap_or_default();
                    if member == "ReadOne" && !read_one {
                        c.reply_error(&m, "org.freedesktop.DBus.Error.UnknownMethod", "no ReadOne").unwrap();
                        continue;
                    }
                    let key = (
                        m.arg(0).and_then(Value::as_str).unwrap_or("").to_string(),
                        m.arg(1).and_then(Value::as_str).unwrap_or("").to_string(),
                    );
                    match their_values.lock().unwrap().get(&key) {
                        Some(v) if member == "ReadOne" => c.reply(&m, vec![Value::variant(v.clone())]).unwrap(),
                        Some(v) => c.reply(&m, vec![Value::variant(Value::variant(v.clone()))]).unwrap(),
                        None => c.reply_error(&m, "org.freedesktop.portal.Error.NotFound", "no such key").unwrap(),
                    }
                }
            });
            is_ready.recv_timeout(TIMEOUT).unwrap();
            FakePortal { values, signals, stop, thread: Some(thread) }
        }

        /// A value changed, as the desktop changes it.
        fn set(&self, namespace: &str, key: &str, value: Value) {
            self.values.lock().unwrap().insert((namespace.into(), key.into()), value.clone());
            let s =
                Message::signal("/org/freedesktop/portal/desktop", "org.freedesktop.portal.Settings", "SettingChanged")
                    .with_body(vec![Value::str(namespace), Value::str(key), Value::variant(value)]);
            self.signals.send(s).unwrap();
        }
    }

    impl Drop for FakePortal {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(t) = self.thread.take() {
                t.join().unwrap();
            }
        }
    }

    fn rgb(r: f64, g: f64, b: f64) -> Value {
        Value::Struct(vec![Value::Double(r), Value::Double(g), Value::Double(b)])
    }

    fn desktop_values() -> Vec<(&'static str, &'static str, Value)> {
        vec![
            ("org.freedesktop.appearance", "accent-color", rgb(1.0, 0.5, 0.0)),
            ("org.freedesktop.appearance", "color-scheme", Value::Uint32(1)),
            ("org.gnome.desktop.wm.preferences", "button-layout", Value::str("close,minimize:")),
            ("org.gnome.desktop.interface", "text-scaling-factor", Value::Double(1.25)),
        ]
    }

    pub fn portal_settings_are_read_and_followed() {
        let Some(bus) = TestBus::start() else { return };
        for read_one in [true, false] {
            let portal = FakePortal::start(&bus, read_one, &desktop_values());
            let (notified, notify) = counter();
            let options = PortalOptions { address: Some(bus.address.clone()), accent: true };
            let settings = DesktopSettings::new(notify, options);
            assert!(settings.listening());
            assert!(wait_for(TIMEOUT, || settings.text_scaling_factor().is_some()), "read_one: {read_one}");
            assert_eq!(settings.accent(), Some(Color::new(1.0, 0.5, 0.0, 1.0)));
            assert_eq!(settings.dark_scheme(), Some(true));
            assert_eq!(settings.button_layout().as_deref(), Some("close,minimize:"));
            assert_eq!(settings.text_scaling_factor(), Some(1.25));
            assert!(notified.load(Ordering::SeqCst) > 0);
            // Followed as they change: a light preference, no accent, a bigger text.
            let before = notified.load(Ordering::SeqCst);
            portal.set("org.freedesktop.appearance", "color-scheme", Value::Uint32(2));
            portal.set("org.freedesktop.appearance", "accent-color", rgb(-1.0, -1.0, -1.0));
            portal.set("org.gnome.desktop.interface", "text-scaling-factor", Value::Double(1.5));
            portal.set("org.gnome.desktop.interface", "cursor-size", Value::Int32(48)); // (not followed)
            assert!(wait_for(TIMEOUT, || settings.text_scaling_factor() == Some(1.5)));
            assert_eq!(settings.dark_scheme(), Some(false));
            assert_eq!(settings.accent(), None);
            assert!(wait_for(TIMEOUT, || notified.load(Ordering::SeqCst) >= before + 3));
            // The same value again: nothing told.
            let now = notified.load(Ordering::SeqCst);
            portal.set("org.freedesktop.appearance", "color-scheme", Value::Uint32(2));
            std::thread::sleep(Duration::from_millis(200));
            assert_eq!(notified.load(Ordering::SeqCst), now);
            drop(settings);
        }
        // KOMPOZ_NO_DESKTOP_ACCENT: the rest only.
        let _portal = FakePortal::start(&bus, true, &desktop_values());
        let (_, notify) = counter();
        let settings =
            DesktopSettings::new(notify, PortalOptions { address: Some(bus.address.clone()), accent: false });
        assert!(wait_for(TIMEOUT, || settings.text_scaling_factor().is_some()));
        assert_eq!((settings.accent(), settings.dark_scheme()), (None, Some(true)));
        // No bus: nothing.
        let (_, notify) = counter();
        let none = DesktopSettings::new(notify, PortalOptions { address: None, accent: true });
        assert!(!none.listening() && none.settings() == Default::default());
    }

    /// A file chooser portal of the test's: each OpenFile / SaveFile call's arguments sent to the test, answered
    /// with the next of `answers` (a Response's code and URIs) on the Request's path (the token's, or with
    /// `own_path` one of its own as older portals answer).
    fn file_chooser_portal(
        bus: &TestBus,
        answers: Vec<(u32, Vec<&'static str>)>,
        own_path: bool,
    ) -> (mpsc::Receiver<(String, Vec<Value>)>, JoinHandle<()>) {
        let (asked, heard) = mpsc::channel();
        let (ready, is_ready) = mpsc::channel();
        let mut c = bus.connect();
        let thread = std::thread::spawn(move || {
            assert_eq!(c.request_name("org.freedesktop.portal.Desktop", 4).unwrap(), 1);
            ready.send(()).unwrap();
            for (code, uris) in answers {
                let call = loop {
                    let m = c.read(Some(TIMEOUT), None).unwrap().expect("a call to the portal");
                    if m.kind == MessageType::MethodCall
                        && m.interface.as_deref() == Some("org.freedesktop.portal.FileChooser")
                    {
                        break m;
                    }
                };
                let options = call.arg(2).unwrap().clone();
                let token = options
                    .get("handle_token")
                    .map(Value::unwrap_variants)
                    .and_then(Value::as_str)
                    .unwrap()
                    .to_string();
                let sender = call.sender.clone().unwrap().trim_start_matches(':').replace('.', "_");
                let path = if own_path {
                    "/org/freedesktop/portal/desktop/request/other/7".to_string()
                } else {
                    format!("/org/freedesktop/portal/desktop/request/{sender}/{token}")
                };
                c.reply(&call, vec![Value::path(path.clone())]).unwrap();
                asked.send((call.member.clone().unwrap(), call.body.clone())).unwrap();
                let uris = Value::array(Type::String, uris.iter().map(|u| Value::str(*u)).collect());
                let results =
                    Value::dict(Type::String, Type::Variant, vec![(Value::str("uris"), Value::variant(uris))]);
                let response = Message::signal(&path, "org.freedesktop.portal.Request", "Response")
                    .with_body(vec![Value::Uint32(code), results]);
                c.send(&response).unwrap();
            }
        });
        is_ready.recv_timeout(TIMEOUT).unwrap();
        (heard, thread)
    }

    pub fn file_chooser_asks_the_portal_then_zenity_and_kdialog() {
        let Some(bus) = TestBus::start() else { return };
        let options = ChooserOptions { address: Some(bus.address.clone()), only: None, programs: None };
        // The portal: an open dialog's files (URIs, as it gives them), its arguments as the request says.
        let open = FileDialogRequest {
            multiple: true,
            r#type: FileKitType::File(["txt"]),
            directory: "/home/ada".into(),
            ..FileDialogRequest::default()
        };
        let (heard, portal) = file_chooser_portal(
            &bus,
            vec![(0, vec!["file:///home/ada/a%20b.txt", "file:///home/ada/c.txt"]), (1, vec![]), (2, vec![])],
            false,
        );
        let r = choose(&options, "x11:1c00007", "Dosyaları Aç", &open);
        assert_eq!(
            r,
            FileDialogResult::chosen(vec!["file:///home/ada/a%20b.txt".into(), "file:///home/ada/c.txt".into()])
        );
        let (member, body) = heard.recv_timeout(TIMEOUT).unwrap();
        assert_eq!(member, "OpenFile");
        assert_eq!((body[0].as_str(), body[1].as_str()), (Some("x11:1c00007"), Some("Dosyaları Aç")));
        let flag = |o: &Value, k: &str| o.get(k).map(Value::unwrap_variants).and_then(Value::as_bool);
        assert_eq!((flag(&body[2], "multiple"), flag(&body[2], "modal")), (Some(true), Some(true)));
        let filter = body[2].get("current_filter").map(Value::unwrap_variants).unwrap();
        assert_eq!(filter.fields().unwrap()[0].as_str(), Some("txt"));
        // Cancelled; failed; a save dialog's name.
        let save = FileDialogRequest {
            kind: FileDialogKind::SaveFile,
            suggested_name: "notlar".into(),
            default_extension: Some("md".into()),
            ..FileDialogRequest::default()
        };
        assert_eq!(choose(&options, "", "Kaydet", &save), FileDialogResult::cancelled());
        let (member, body) = heard.recv_timeout(TIMEOUT).unwrap();
        assert_eq!(member, "SaveFile");
        let name = body[2].get("current_name").map(Value::unwrap_variants).and_then(Value::as_str);
        assert_eq!(name, Some("notlar.md"));
        assert!(
            choose(
                &options,
                "",
                "Klasör Seç",
                &FileDialogRequest { kind: FileDialogKind::OpenDirectory, ..Default::default() }
            )
            .error
            .is_some()
        );
        let (_, body) = heard.recv_timeout(TIMEOUT).unwrap();
        assert_eq!(flag(&body[2], "directory"), Some(true));
        portal.join().unwrap();
        // An older portal answering on a Request path of its own.
        let (_heard, portal) = file_chooser_portal(&bus, vec![(0, vec!["file:///x.txt"])], true);
        assert_eq!(choose(&options, "", "Aç", &FileDialogRequest::default()).files, ["file:///x.txt"]);
        portal.join().unwrap();
        // No portal on the bus: zenity's (a script of the test's), then kdialog's where there is no zenity.
        let programs = std::env::temp_dir().join(format!("kompoz-file-chooser-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&programs);
        std::fs::create_dir_all(&programs).unwrap();
        let script = |name: &str, code: i32, out: &str| {
            use std::os::unix::fs::PermissionsExt;
            let path = programs.join(name);
            let log = programs.join(format!("{name}.args"));
            std::fs::write(
                &path,
                format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\nprintf '{out}'\nexit {code}\n", log.display()),
            )
            .unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        script("zenity", 0, "/home/ada/a.txt\\n/home/ada/b.txt\\n");
        let only = |o: &str| ChooserOptions {
            address: Some(bus.address.clone()),
            only: Some(o.into()),
            programs: Some(programs.clone()),
        };
        let r = choose(&only("zenity"), "", "Dosyaları Aç", &open);
        assert_eq!(r.files, ["/home/ada/a.txt", "/home/ada/b.txt"]);
        let args = std::fs::read_to_string(programs.join("zenity.args")).unwrap();
        assert!(
            args.contains("--multiple")
                && args.contains("--title=Dosyaları Aç")
                && args.contains("--filename=/home/ada/")
        );
        // (no portal there: zenity's, without KOMPOZ_FILE_DIALOG too)
        let any = ChooserOptions { address: Some(bus.address.clone()), only: None, programs: Some(programs.clone()) };
        assert_eq!(choose(&any, "", "Aç", &open).files.len(), 2);
        script("kdialog", 1, "");
        assert_eq!(choose(&only("kdialog"), "", "Kaydet", &save), FileDialogResult::cancelled());
        let args = std::fs::read_to_string(programs.join("kdialog.args")).unwrap();
        assert!(args.contains("--getsavefilename\n./notlar.md"));
        script("kdialog", 3, "");
        assert!(choose(&only("kdialog"), "", "Kaydet", &save).error.unwrap().contains("kdialog"));
        let _ = std::fs::remove_dir_all(&programs);
        // None of them: why.
        let nothing = ChooserOptions { address: None, only: Some("portal".into()), programs: None };
        assert!(choose(&nothing, "", "Aç", &open).error.unwrap().contains("no file dialog"));
    }

    pub fn desktop_services_tell_the_app() {
        let Some(bus) = TestBus::start() else { return };
        let portal = FakePortal::start(&bus, true, &desktop_values());
        let (woken, wake) = counter();
        let mut desktop = DesktopServices::new();
        // Before the desktop says: Minimize, Maximize, Close at the end.
        let bar = desktop.title_bar(false, true, true);
        assert_eq!(
            (bar.start, bar.end),
            (vec![], vec![WindowButton::Minimize, WindowButton::Maximize, WindowButton::Close])
        );
        let options = DesktopOptions {
            portal: PortalOptions { address: Some(bus.address.clone()), accent: true },
            atspi: AtspiOptions { forced: Some(false), ..AtspiOptions::default() },
            wallpaper: WallpaperOptions { config_home: PathBuf::new(), desktop: String::new(), enabled: false },
            tray: None,
        };
        desktop.start_with("Test app", wake, options);
        let mut events = Vec::new();
        assert!(wait_for(TIMEOUT, || {
            events.extend(desktop.take_events());
            desktop.font_scale().is_some() && desktop.button_layout().is_some()
        }));
        assert!(woken.load(Ordering::SeqCst) > 0);
        assert!(events.contains(&Event::AccentChanged) && events.contains(&Event::MetricsChanged), "{events:?}");
        assert!(desktop.dark_theme());
        assert_eq!(desktop.accent(), Some(Color::new(1.0, 0.5, 0.0, 1.0)));
        assert_eq!(desktop.font_scale(), Some(1.25));
        let bar = desktop.title_bar(true, false, true); // (a window manager that can't minimize)
        assert_eq!((bar.start, bar.end, bar.maximized), (vec![WindowButton::Close], vec![], true));
        // The text size alone: the metrics, not the accent.
        portal.set("org.gnome.desktop.interface", "text-scaling-factor", Value::Double(2.0));
        let mut events = Vec::new();
        assert!(wait_for(TIMEOUT, || {
            events.extend(desktop.take_events());
            desktop.font_scale() == Some(2.0)
        }));
        assert_eq!(events, vec![Event::MetricsChanged]);
        // The accent alone.
        portal.set("org.freedesktop.appearance", "accent-color", rgb(0.0, 0.0, 1.0));
        let mut events = Vec::new();
        assert!(wait_for(TIMEOUT, || {
            events.extend(desktop.take_events());
            !events.is_empty()
        }));
        assert_eq!(events, vec![Event::AccentChanged]);
        assert_eq!(desktop.accent(), Some(Color::new(0.0, 0.0, 1.0, 1.0)));
        desktop.stop();
        assert!(desktop.take_events().is_empty());
    }

    // ---- AT-SPI ----

    /// The other end of the bridge: a connection to the test bus that answers what the bridge asks (`answer`: true
    /// if it replied) and keeps the signals it hears, as "Member detail detail1 detail2 object data".
    struct Peer {
        c: Connection,
        bridge: String,
        answer: Option<Box<dyn FnMut(&mut Connection, &Message) -> bool>>,
        heard: Vec<String>,
        last_error: String,
    }

    /// A path's last element.
    fn last(path: &str) -> &str {
        &path[path.rfind('/').map_or(0, |i| i + 1)..]
    }

    impl Peer {
        fn new(bus: &TestBus) -> Peer {
            let mut c = bus.connect();
            for interface in
                ["org.a11y.atspi.Event.Object", "org.a11y.atspi.Event.Window", "org.a11y.atspi.Event.Focus"]
            {
                c.add_match(&MatchRule::signal().interface(interface)).unwrap();
            }
            Peer { c, bridge: String::new(), answer: None, heard: Vec::new(), last_error: String::new() }
        }

        fn own(&mut self, name: &str) -> bool {
            self.c.request_name(name, 4).unwrap() == 1
        }

        fn take(&mut self, m: Message) {
            match m.kind {
                MessageType::MethodCall => {
                    let answered = match self.answer.as_mut() {
                        Some(answer) => answer(&mut self.c, &m),
                        None => false,
                    };
                    if !answered {
                        self.c.reply_error(&m, "org.freedesktop.DBus.Error.UnknownMethod", "no").unwrap();
                    }
                }
                MessageType::Signal
                    if m.interface.as_deref().is_some_and(|i| i.starts_with("org.a11y.atspi.Event")) =>
                {
                    let s = |i: usize| m.arg(i).and_then(Value::as_str).unwrap_or("").to_string();
                    let n = |i: usize| m.arg(i).and_then(Value::as_i32).unwrap_or(0);
                    let mut line = format!(
                        "{} {} {} {} {}",
                        m.member.as_deref().unwrap(),
                        s(0),
                        n(1),
                        n(2),
                        last(m.path.as_deref().unwrap())
                    );
                    match m.arg(3).map(Value::unwrap_variants) {
                        Some(Value::String(t)) => line += &format!(" {t}"),
                        Some(Value::Double(d)) => line += &format!(" {}", *d as i32),
                        Some(Value::Struct(f)) => line += &format!(" {}", last(f[1].as_str().unwrap())),
                        _ => {}
                    }
                    self.heard.push(line);
                }
                _ => {}
            }
        }

        /// Messages for `ms` milliseconds, or until `done`.
        fn serve(&mut self, ms: u64, mut done: impl FnMut(&Peer) -> bool) -> bool {
            let end = Instant::now() + Duration::from_millis(ms);
            while Instant::now() < end {
                if done(self) {
                    return true;
                }
                if let Some(m) = self.c.read(Some(Duration::from_millis(10)), None).unwrap() {
                    self.take(m);
                }
            }
            done(self)
        }

        fn heard_line(&self, line: &str) -> bool {
            self.heard.iter().any(|h| h == line)
        }

        /// A call to the bridge: its reply's values (an error's name kept).
        fn call(&mut self, path: &str, interface: &str, method: &str, args: Vec<Value>) -> Option<Vec<Value>> {
            let m = Message::method_call(Some(&self.bridge), path, Some(interface), method).with_body(args);
            match self.c.call(m, TIMEOUT) {
                Ok(reply) => Some(reply.body),
                Err(Error::Remote { name, .. }) => {
                    self.last_error = name;
                    None
                }
                Err(e) => panic!("{e}"),
            }
        }

        fn succeeds(&mut self, path: &str, interface: &str, method: &str, args: Vec<Value>) -> bool {
            self.call(path, interface, method, args).is_some()
        }

        fn ask(&mut self, path: &str, interface: &str, method: &str, args: Vec<Value>) -> Vec<Value> {
            self.call(path, interface, method, args).unwrap_or_else(|| panic!("{path} {method}: {}", self.last_error))
        }

        fn property(&mut self, path: &str, interface: &str, name: &str) -> String {
            let reply = self.ask(path, "org.freedesktop.DBus.Properties", "Get", vec![interface.into(), name.into()]);
            match reply[0].unwrap_variants() {
                Value::String(s) => s.clone(),
                Value::Int32(i) => i.to_string(),
                Value::Double(d) => format!("{d:.6}")[..4].to_string(),
                Value::Struct(f) => format!("{} {}", f[0].as_str().unwrap(), f[1].as_str().unwrap()),
                _ => "?".into(),
            }
        }

        fn children(&mut self, path: &str) -> Vec<String> {
            let reply = self.ask(path, "org.a11y.atspi.Accessible", "GetChildren", vec![]);
            reply[0]
                .items()
                .unwrap()
                .iter()
                .map(|r| last(r.fields().unwrap()[1].as_str().unwrap()).to_string())
                .collect()
        }

        fn role(&mut self, path: &str) -> u32 {
            self.ask(path, "org.a11y.atspi.Accessible", "GetRole", vec![])[0].as_u32().unwrap()
        }

        fn state(&mut self, path: &str, which: u32) -> bool {
            let reply = self.ask(path, "org.a11y.atspi.Accessible", "GetState", vec![]);
            let bits: Vec<u32> = reply[0].items().unwrap().iter().map(|v| v.as_u32().unwrap()).collect();
            bits[(which / 32) as usize] >> (which % 32) & 1 != 0
        }

        fn extents(&mut self, path: &str, coord_type: u32) -> String {
            let reply = self.ask(path, "org.a11y.atspi.Component", "GetExtents", vec![Value::Uint32(coord_type)]);
            let f: Vec<String> = reply[0].fields().unwrap().iter().map(|v| v.as_i32().unwrap().to_string()).collect();
            f.join(" ")
        }

        fn text(&mut self, path: &str, interface: &str, method: &str, args: Vec<Value>) -> String {
            let reply = self.ask(path, interface, method, args);
            let mut out = reply[0].as_str().unwrap().to_string();
            for v in &reply[1..] {
                if let Some(i) = v.as_i32() {
                    out += &format!(" {i}");
                }
            }
            out
        }

        fn boolean(&mut self, path: &str, interface: &str, method: &str, args: Vec<Value>) -> bool {
            self.ask(path, interface, method, args)[0].as_bool().unwrap()
        }
    }

    const A11Y: &str = "/org/a11y/atspi/accessible/";
    const ROOT: &str = "/org/a11y/atspi/accessible/root";
    const WINDOW: &str = "/org/a11y/atspi/accessible/0/window";

    fn node(id: u64) -> String {
        format!("{A11Y}0/{id}")
    }

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::new(x, y, x + w, y + h)
    }

    fn test_tree() -> Vec<AccessibilityNode> {
        let n = |id: u64| AccessibilityNode { id, enabled: true, ..AccessibilityNode::default() };
        vec![
            AccessibilityNode { bounds: rect(10.0, 20.0, 30.0, 40.0), label: "OK".into(), clickable: true, ..n(1) },
            AccessibilityNode {
                bounds: rect(0.0, 70.0, 24.0, 24.0),
                role: Some(Role::Checkbox),
                clickable: true,
                checked: Some(false),
                ..n(2)
            },
            AccessibilityNode {
                bounds: rect(0.0, 100.0, 200.0, 56.0),
                label: "Name".into(),
                value: "héllo wörld".into(),
                editable: true,
                text_layout: Some(Arc::new(field_layout())),
                ..n(3)
            },
            AccessibilityNode {
                bounds: rect(0.0, 160.0, 200.0, 40.0),
                state_description: "3".into(),
                range: Some(ProgressBarRangeInfo { current: 3.0, range: 0.0..=10.0, steps: 4 }),
                settable: true,
                ..n(4)
            },
            AccessibilityNode {
                bounds: rect(0.0, 200.0, 200.0, 100.0),
                scrollable: true,
                custom_actions: vec!["Archive".into()],
                ..n(5)
            },
            AccessibilityNode { parent: Some(5), bounds: rect(0.0, 210.0, 200.0, 20.0), label: "Item".into(), ..n(6) },
            AccessibilityNode {
                bounds: rect(0.0, 300.0, 200.0, 56.0),
                value: "abc".into(),
                editable: true,
                password: true,
                ..n(7)
            },
        ]
    }

    /// "héllo wörld" laid out 8 px a character from 10, 110, wrapped after "héllo " (20 px lines).
    fn field_layout() -> PlatformTextLayout {
        let text = "héllo wörld";
        let characters = text
            .char_indices()
            .enumerate()
            .map(|(i, (start, c))| {
                let (line, column) = if i < 6 { (0, i) } else { (1, i - 6) };
                let (x, y) = (10.0 + 8.0 * column as f32, 110.0 + 20.0 * line as f32);
                let rect = Rect::new(x, y, x + 8.0, y + 20.0);
                CharacterBounds { start, end: start + c.len_utf8(), rect, rtl: false, line }
            })
            .collect();
        let line = |start, end, y: f32, right| LineBounds {
            start,
            end,
            rect: Rect::new(10.0, y, right, y + 20.0),
            baseline: y + 16.0,
            rtl: false,
        };
        PlatformTextLayout {
            text: text.into(),
            characters,
            lines: vec![line(0, 7, 110.0, 58.0), line(7, 13, 130.0, 50.0)],
            end_cursor: Rect::new(50.0, 130.0, 50.0, 150.0),
            inner_text_field_bounds: rect(0.0, 100.0, 200.0, 56.0),
            decoration_box_bounds: rect(0.0, 100.0, 200.0, 56.0),
            transform: Default::default(),
        }
    }

    fn window(focused: bool, title: &str) -> Window {
        Window { x: 100.0, y: 50.0, width: 400.0, height: 300.0, px_to_points: 2.0, focused, title: title.into() }
    }

    fn s(v: &str) -> Value {
        Value::str(v)
    }

    pub fn atspi_bridge_serves_the_tree() {
        let Some(bus) = TestBus::start() else { return };
        let mut peer = Peer::new(&bus);
        assert!(peer.own("org.a11y.atspi.Registry"));
        let embedded = Rc::new(RefCell::new(None::<(String, String)>));
        let e = embedded.clone();
        peer.answer = Some(Box::new(move |c, m| {
            if m.member.as_deref() != Some("Embed") {
                return false;
            }
            let reference = m.arg(0).and_then(Value::fields).unwrap();
            *e.borrow_mut() = Some((reference[0].as_str().unwrap().into(), reference[1].as_str().unwrap().into()));
            c.reply(m, vec![Value::Struct(vec![s("org.a11y.atspi.Registry"), Value::path(ROOT)])]).unwrap();
            true
        }));
        let (notified, notify) = counter();
        let options = AtspiOptions {
            session_address: Some(bus.address.clone()),
            a11y_address: Some(bus.address.clone()),
            forced: Some(true),
        };
        let bridge = AtspiBridge::new("Test app", notify, options);
        assert!(bridge.listening());
        assert!(peer.serve(3000, |_| bridge.active())); // connected, and into the registry's desktop
        let (name, path) = embedded.borrow().clone().expect("embedded");
        assert_eq!(path, ROOT);
        peer.bridge = name;
        assert!(bridge.take_tree_request(0) && !bridge.take_tree_request(0));
        bridge.publish(0, test_tree(), window(true, "Main"));
        peer.serve(300, |_| false);
        assert!(peer.heard_line("Activate  0 0 window Main"), "{:?}", peer.heard);
        assert!(peer.heard_line("StateChanged active 1 0 window"));

        // The application, its window, the nodes in it.
        assert_eq!((peer.role(ROOT), peer.role(WINDOW)), (75, 23));
        assert_eq!(peer.property(ROOT, "org.a11y.atspi.Accessible", "Name"), "Test app");
        assert_eq!(
            peer.property(ROOT, "org.a11y.atspi.Accessible", "Parent"),
            "org.a11y.atspi.Registry /org/a11y/atspi/accessible/root"
        );
        assert_eq!(peer.property(ROOT, "org.a11y.atspi.Application", "ToolkitName"), "KompozR");
        assert_eq!(peer.children(ROOT), ["window"]);
        assert_eq!(peer.property(WINDOW, "org.a11y.atspi.Accessible", "Name"), "Main");
        let bridge_name = peer.bridge.clone();
        assert_eq!(peer.property(WINDOW, "org.a11y.atspi.Accessible", "Parent"), format!("{bridge_name} {ROOT}"));
        assert_eq!(peer.children(WINDOW), ["1", "2", "3", "4", "5", "7"]);
        assert!(peer.state(WINDOW, 1)); // active
        assert_eq!(peer.extents(WINDOW, 0), "100 50 400 300");
        // A button: where it is (px to points, from the screen, the window, its parent), what it does.
        assert_eq!(peer.role(&node(1)), 43);
        assert_eq!(peer.property(&node(1), "org.a11y.atspi.Accessible", "Name"), "OK");
        assert_eq!(peer.property(&node(1), "org.a11y.atspi.Accessible", "Parent"), format!("{bridge_name} {WINDOW}"));
        assert_eq!(peer.extents(&node(1), 0), "120 90 60 80");
        assert_eq!(peer.extents(&node(1), 1), "20 40 60 80");
        assert_eq!(peer.extents(&node(6), 2), "0 20 400 40");
        assert!(
            peer.state(&node(1), 8) && peer.state(&node(1), 24) && peer.state(&node(1), 11) && peer.state(&node(1), 30)
        );
        assert!(!peer.state(&node(1), 12) && !peer.state(&node(1), 7));
        assert_eq!(peer.text(&node(1), "org.a11y.atspi.Action", "GetName", vec![Value::Int32(0)]), "click");
        assert!(peer.boolean(&node(1), "org.a11y.atspi.Action", "DoAction", vec![Value::Int32(0)]));
        assert!(!peer.boolean(&node(1), "org.a11y.atspi.Action", "DoAction", vec![Value::Int32(1)]));
        assert!(notified.load(Ordering::SeqCst) > 0); // the main loop woken
        let requests = bridge.take_requests(0);
        assert_eq!(requests, [Request { window: 0, id: 1, action: SemanticsAction::Click }]);
        assert!(bridge.take_requests(0).is_empty());
        assert!(!peer.succeeds(&node(1), "org.a11y.atspi.Text", "GetText", vec![Value::Int32(0), Value::Int32(-1)]));
        assert_eq!(peer.last_error, "org.freedesktop.DBus.Error.UnknownMethod"); // a button has no text
        // A checkbox.
        assert_eq!(peer.role(&node(2)), 7);
        assert!(peer.state(&node(2), 41) && !peer.state(&node(2), 4));
        // A text field: offsets in characters, words, what is set.
        let text = "org.a11y.atspi.Text";
        let editable = "org.a11y.atspi.EditableText";
        let (i, u) = (Value::Int32, Value::Uint32);
        assert_eq!(peer.role(&node(3)), 79);
        assert!(peer.state(&node(3), 7) && peer.state(&node(3), 11));
        assert_eq!(peer.property(&node(3), text, "CharacterCount"), "11");
        assert_eq!(peer.text(&node(3), text, "GetText", vec![i(1), i(3)]), "él");
        assert_eq!(peer.text(&node(3), text, "GetText", vec![i(6), i(-1)]), "wörld");
        assert_eq!(peer.text(&node(3), text, "GetStringAtOffset", vec![i(7), u(1)]), "wörld 6 11");
        assert_eq!(peer.text(&node(3), text, "GetStringAtOffset", vec![i(5), u(1)]), "héllo  0 6");
        assert_eq!(peer.text(&node(3), text, "GetStringAtOffset", vec![i(1), u(0)]), "é 1 2");
        assert_eq!(peer.text(&node(3), text, "GetTextAfterOffset", vec![i(1), u(1)]), "wörld 6 11");
        assert_eq!(peer.text(&node(3), text, "GetTextBeforeOffset", vec![i(7), u(1)]), "héllo  0 6");
        // (its line as laid out: wrapped after "héllo ")
        assert_eq!(peer.text(&node(3), text, "GetTextAtOffset", vec![i(3), u(5)]), "héllo  0 6");
        assert_eq!(peer.ask(&node(3), text, "GetCharacterAtOffset", vec![i(1)])[0], i(0xE9));
        assert!(peer.boolean(&node(3), editable, "SetTextContents", vec![s("x")]));
        assert!(peer.boolean(&node(3), editable, "DeleteText", vec![i(0), i(6)]));
        assert!(peer.boolean(&node(3), editable, "InsertText", vec![i(5), s("!?"), i(1)]));
        assert!(peer.boolean(&node(3), "org.a11y.atspi.Component", "GrabFocus", vec![]));
        assert!(peer.boolean(&node(1), "org.a11y.atspi.Component", "GrabFocus", vec![])); // a button: Tab goes to it
        assert!(!peer.boolean(&node(6), "org.a11y.atspi.Component", "GrabFocus", vec![])); // a label: nothing to focus
        let requests = bridge.take_requests(0);
        assert_eq!(
            requests,
            [
                Request { window: 0, id: 3, action: SemanticsAction::SetText("x".into()) },
                Request { window: 0, id: 3, action: SemanticsAction::SetText("wörld".into()) },
                Request { window: 0, id: 3, action: SemanticsAction::SetText("héllo! wörld".into()) },
                Request { window: 0, id: 3, action: SemanticsAction::Focus },
                Request { window: 0, id: 1, action: SemanticsAction::Focus },
            ]
        );
        // Where its characters are (its text layout: px to points, from the screen or the window), which one is at
        // a point, its lines as laid out (soft wrapped after "héllo ").
        let extents = |peer: &mut Peer, method: &str, args: Vec<Value>| {
            let reply = peer.ask(&node(3), text, method, args);
            reply.iter().map(|v| v.as_i32().unwrap().to_string()).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(extents(&mut peer, "GetCharacterExtents", vec![i(1), u(1)]), "36 220 16 40");
        assert_eq!(extents(&mut peer, "GetCharacterExtents", vec![i(1), u(0)]), "136 270 16 40");
        assert_eq!(extents(&mut peer, "GetCharacterExtents", vec![i(11), u(1)]), "100 260 0 40"); // the end's caret
        assert_eq!(extents(&mut peer, "GetRangeExtents", vec![i(4), i(8), u(1)]), "20 220 96 80");
        assert_eq!(extents(&mut peer, "GetCharacterExtents", vec![i(40), u(1)]), "0 200 400 112"); // past it: the field
        assert_eq!(peer.ask(&node(3), text, "GetOffsetAtPoint", vec![i(44), i(280), u(1)])[0], i(7));
        assert_eq!(peer.ask(&node(3), text, "GetOffsetAtPoint", vec![i(144), i(330), u(0)])[0], i(7));
        assert_eq!(peer.ask(&node(3), text, "GetOffsetAtPoint", vec![i(390), i(280), u(1)])[0], i(-1));
        assert_eq!(peer.text(&node(3), text, "GetTextAtOffset", vec![i(7), u(5)]), "wörld 6 11");
        assert_eq!(peer.text(&node(3), text, "GetTextAtOffset", vec![i(2), u(5)]), "héllo  0 6");
        // A password field: what is typed isn't said.
        assert_eq!(peer.role(&node(7)), 40);
        assert_eq!(peer.text(&node(7), text, "GetText", vec![i(0), i(-1)]), "•••");
        // A slider.
        let value = "org.a11y.atspi.Value";
        assert_eq!(peer.role(&node(4)), 51);
        assert_eq!(peer.property(&node(4), value, "CurrentValue"), "3.00");
        assert_eq!(peer.property(&node(4), value, "MaximumValue"), "10.0");
        assert_eq!(peer.property(&node(4), value, "MinimumIncrement"), "2.00");
        assert_eq!(peer.property(&node(4), value, "Text"), "3");
        assert_eq!(peer.property(&node(4), "org.a11y.atspi.Accessible", "Description"), "3");
        let set = vec![s(value), s("CurrentValue"), Value::variant(Value::Double(7.0))];
        assert!(peer.succeeds(&node(4), "org.freedesktop.DBus.Properties", "Set", set));
        assert_eq!(bridge.take_requests(0), [Request { window: 0, id: 4, action: SemanticsAction::SetProgress(7.0) }]);
        // A scrolling list: its actions (its own too), the node in it.
        let action = "org.a11y.atspi.Action";
        assert_eq!((peer.role(&node(5)), peer.role(&node(6))), (49, 29));
        assert_eq!(peer.children(&node(5)), ["6"]);
        assert_eq!(peer.property(&node(5), action, "NActions"), "3");
        assert_eq!(peer.text(&node(5), action, "GetName", vec![i(2)]), "Archive");
        assert!(peer.boolean(&node(5), action, "DoAction", vec![i(1)]));
        assert!(peer.boolean(&node(5), action, "DoAction", vec![i(2)]));
        assert_eq!(
            bridge.take_requests(0),
            [
                Request { window: 0, id: 5, action: SemanticsAction::ScrollBackward },
                Request { window: 0, id: 5, action: SemanticsAction::CustomAction(0) }
            ]
        );
        let mut interfaces = |path: &str| {
            let reply = peer.ask(path, "org.a11y.atspi.Accessible", "GetInterfaces", vec![]);
            reply[0].items().unwrap().iter().map(|v| v.as_str().unwrap().to_string() + " ").collect::<String>()
        };
        assert_eq!(interfaces(&node(6)), "org.a11y.atspi.Accessible org.a11y.atspi.Component "); // a label does nothing
        assert!(interfaces(&node(1)).contains("org.a11y.atspi.Action"));
        let accessible = "org.a11y.atspi.Accessible";
        assert_eq!(peer.ask(&node(6), accessible, "GetIndexInParent", vec![])[0], i(0));
        assert_eq!(peer.ask(&node(3), accessible, "GetIndexInParent", vec![])[0], i(2));
        let mut child_at = |path: &str, index: i32| {
            let reply = peer.ask(path, accessible, "GetChildAtIndex", vec![i(index)]);
            reply[0].fields().unwrap()[1].as_str().unwrap().to_string()
        };
        assert_eq!(child_at(WINDOW, 2), node(3));
        assert_eq!(child_at(WINDOW, 6), "/org/a11y/atspi/null");
        let component = "org.a11y.atspi.Component";
        let at_point = peer.ask(&node(5), component, "GetAccessibleAtPoint", vec![i(150), i(475), u(0)]);
        assert_eq!(at_point[0].fields().unwrap()[1].as_str().unwrap(), node(6));
        assert_eq!(peer.ask(&node(5), component, "Contains", vec![i(150), i(800), u(0)])[0], Value::Boolean(false));
        // Introspection, and Peer's methods.
        let xml = peer.ask(&node(4), "org.freedesktop.DBus.Introspectable", "Introspect", vec![]);
        assert!(xml[0].as_str().unwrap().contains("<interface name=\"org.a11y.atspi.Value\"/>"));
        assert!(peer.succeeds(&node(1), "org.freedesktop.DBus.Peer", "Ping", vec![]));
        // What isn't there.
        assert!(!peer.succeeds(&node(99), accessible, "GetRole", vec![]));
        assert_eq!(peer.last_error, "org.freedesktop.DBus.Error.UnknownObject");
        assert!(!peer.succeeds(&node(1), accessible, "Frobnicate", vec![]));
        assert_eq!(peer.last_error, "org.freedesktop.DBus.Error.UnknownMethod");
        assert!(peer.succeeds("/org/a11y/atspi/cache", "org.a11y.atspi.Cache", "GetItems", vec![]));

        // What changed is told.
        let mut next = test_tree();
        next[0].label = "Done".into();
        next[0].live_region = Some(LiveRegionMode::Polite);
        next[1].checked = Some(true);
        next[2].value = "héllo, wörld".into();
        next[2].focused = true;
        next[3].range.as_mut().unwrap().current = 5.0;
        next.remove(5); // the list's item
        next.push(AccessibilityNode { id: 8, label: "New".into(), enabled: true, ..AccessibilityNode::default() });
        peer.heard.clear();
        bridge.publish(0, next.clone(), window(false, "Main"));
        peer.serve(300, |_| false);
        let lines = [
            "PropertyChange accessible-name 0 0 1 Done",
            "Announcement  1 0 1 Done",
            "StateChanged checked 1 0 2",
            "TextChanged insert 5 1 3 ,",
            "PropertyChange accessible-value 0 0 4 5",
            "ChildrenChanged remove 0 0 5 6",
            "ChildrenChanged add 6 0 window 8",
            "Deactivate  0 0 window Main",
            "StateChanged active 0 0 window",
            "StateChanged focused 1 0 3",
            "Focus  0 0 3",
        ];
        for line in lines {
            assert!(peer.heard_line(line), "not heard: {line} (heard {:?})", peer.heard);
        }
        assert_eq!(peer.heard.len(), 11, "{:?}", peer.heard);
        // Typed away, and focus going elsewhere.
        let mut after = next;
        after[2].value = "hé  wörld".into();
        after[2].focused = false;
        after[0].live_region = Some(LiveRegionMode::Assertive);
        after[0].state_description = "now".into();
        after[1].enabled = false;
        // (A label with something in it: a panel.)
        after.push(AccessibilityNode {
            id: 9,
            parent: Some(8),
            label: "Inside".into(),
            enabled: true,
            ..Default::default()
        });
        peer.heard.clear();
        bridge.publish(0, after, window(false, "Other"));
        peer.serve(300, |_| false);
        let lines = [
            "TextChanged delete 2 4 3 llo,",
            "TextChanged insert 2 1 3  ",
            "StateChanged focused 0 0 3",
            "Announcement  2 0 1 Done, now",
            "PropertyChange accessible-description 0 0 1 now",
            "PropertyChange accessible-name 0 0 window Other",
            "StateChanged enabled 0 0 2",
            "StateChanged sensitive 0 0 2",
            "ChildrenChanged add 0 0 8 9",
        ];
        for line in lines {
            assert!(peer.heard_line(line), "not heard: {line} (heard {:?})", peer.heard);
        }
        assert_eq!(peer.heard.len(), 9, "{:?}", peer.heard);
        assert_eq!((peer.role(&node(8)), peer.role(&node(9))), (39, 29));
        assert!(!peer.state(&node(2), 8) && !peer.state(&node(2), 24));
        assert!(!peer.boolean(&node(2), component, "GrabFocus", vec![])); // disabled: Tab doesn't go to it
        // In the spaces after a word: that word's.
        assert_eq!(peer.text(&node(3), text, "GetStringAtOffset", vec![i(3), u(1)]), "hé   0 4");
        drop(bridge);
    }

    /// The registry's Embed answered by `peer` (the app's name on the bus kept), a bridge forced on: connected.
    fn embedded_bridge(bus: &TestBus, peer: &mut Peer) -> AtspiBridge {
        assert!(peer.own("org.a11y.atspi.Registry"));
        let embedded = Rc::new(RefCell::new(None::<String>));
        let e = embedded.clone();
        peer.answer = Some(Box::new(move |c, m| {
            if m.member.as_deref() != Some("Embed") {
                return false;
            }
            *e.borrow_mut() = Some(m.arg(0).and_then(Value::fields).unwrap()[0].as_str().unwrap().to_string());
            c.reply(m, vec![Value::Struct(vec![s("org.a11y.atspi.Registry"), Value::path(ROOT)])]).unwrap();
            true
        }));
        let (_, notify) = counter();
        let bridge = AtspiBridge::new("Test app", notify, AtspiOptions { forced: Some(true), ..options_for(bus) });
        assert!(peer.serve(3000, |_| bridge.active()));
        peer.bridge = embedded.borrow().clone().expect("embedded");
        bridge
    }

    /// The paths of an object's children (whole: a window's are under its own key).
    fn child_paths(peer: &mut Peer, path: &str) -> Vec<String> {
        let reply = peer.ask(path, "org.a11y.atspi.Accessible", "GetChildren", vec![]);
        reply[0].items().unwrap().iter().map(|r| r.fields().unwrap()[1].as_str().unwrap().to_string()).collect()
    }

    /// Every window's tree, as GTK's and Qt's apps publish theirs: one application, a frame for each window (by its
    /// key), each with its own nodes (the same ids in two windows are two objects); a window's activation told on its
    /// frame, a screen reader's request kept for the window whose node it names; a window closed taken away with its
    /// subtree (its deactivation, `window:destroy`, the application's ChildrenChanged).
    pub fn atspi_bridge_serves_every_window() {
        let Some(bus) = TestBus::start() else { return };
        let mut peer = Peer::new(&bus);
        let bridge = embedded_bridge(&bus, &mut peer);
        let button = |id: u64, label: &str| AccessibilityNode {
            id,
            label: label.into(),
            clickable: true,
            enabled: true,
            bounds: rect(0.0, 0.0, 50.0, 20.0),
            ..AccessibilityNode::default()
        };
        let frame = |x: f32, focused: bool, title: &str| Window {
            x,
            y: 0.0,
            width: 200.0,
            height: 100.0,
            px_to_points: 1.0,
            focused,
            title: title.into(),
        };
        bridge.publish(0, vec![button(1, "Main's")], frame(0.0, true, "Main"));
        bridge.publish(3, vec![button(1, "Second's"), button(2, "More")], frame(300.0, false, "Second"));
        peer.serve(300, |_| false);
        let main = format!("{A11Y}0/window");
        let second = format!("{A11Y}3/window");
        assert!(peer.heard_line("ChildrenChanged add 0 0 root window"), "{:?}", peer.heard);
        assert!(peer.heard_line("ChildrenChanged add 1 0 root window"), "{:?}", peer.heard);
        assert!(peer.heard_line("Create  0 0 window Second"), "{:?}", peer.heard);
        assert!(peer.heard_line("Activate  0 0 window Main"), "{:?}", peer.heard);
        assert!(!peer.heard_line("Activate  0 0 window Second"), "{:?}", peer.heard);
        assert_eq!(child_paths(&mut peer, ROOT), [main.clone(), second.clone()]);
        assert_eq!(peer.property(ROOT, "org.a11y.atspi.Accessible", "ChildCount"), "2");
        assert_eq!(peer.property(&second, "org.a11y.atspi.Accessible", "Name"), "Second");
        assert_eq!(child_paths(&mut peer, &second), [format!("{A11Y}3/1"), format!("{A11Y}3/2")]);
        assert_eq!(peer.property(&format!("{A11Y}3/1"), "org.a11y.atspi.Accessible", "Name"), "Second's");
        assert_eq!(peer.property(&format!("{A11Y}0/1"), "org.a11y.atspi.Accessible", "Name"), "Main's");
        assert_eq!(peer.ask(&second, "org.a11y.atspi.Accessible", "GetIndexInParent", vec![])[0], Value::Int32(1));
        assert_eq!(peer.extents(&format!("{A11Y}3/2"), 0), "300 0 50 20");
        assert!(peer.state(&main, 1) && !peer.state(&second, 1)); // the main one is active
        // The focus moves to the second window: each frame's activation told.
        peer.heard.clear();
        bridge.publish(0, vec![button(1, "Main's")], frame(0.0, false, "Main"));
        bridge.publish(3, vec![button(1, "Second's"), button(2, "More")], frame(300.0, true, "Second"));
        peer.serve(300, |_| false);
        for line in ["Deactivate  0 0 window Main", "Activate  0 0 window Second", "StateChanged active 1 0 window"] {
            assert!(peer.heard_line(line), "not heard: {line} ({:?})", peer.heard);
        }
        assert!(peer.state(&second, 1) && !peer.state(&main, 1));
        // A click on the second window's node: its request, not the main window's.
        assert!(peer.boolean(&format!("{A11Y}3/2"), "org.a11y.atspi.Action", "DoAction", vec![Value::Int32(0)]));
        assert!(bridge.take_requests(0).is_empty());
        assert_eq!(bridge.take_requests(3), [Request { window: 3, id: 2, action: SemanticsAction::Click }]);
        // The second window closed: gone with its nodes.
        peer.heard.clear();
        bridge.remove_window(3);
        peer.serve(300, |_| false);
        for line in
            ["Deactivate  0 0 window Second", "Destroy  0 0 window Second", "ChildrenChanged remove 1 0 root window"]
        {
            assert!(peer.heard_line(line), "not heard: {line} ({:?})", peer.heard);
        }
        assert_eq!(child_paths(&mut peer, ROOT), [main]);
        assert!(!peer.succeeds(&format!("{A11Y}3/1"), "org.a11y.atspi.Accessible", "GetRole", vec![]));
        assert_eq!(peer.last_error, "org.freedesktop.DBus.Error.UnknownObject");
        assert!(!peer.succeeds(&second, "org.a11y.atspi.Accessible", "GetRole", vec![]));
        // Open again: a new child, its tree asked for again on the next connection.
        assert!(bridge.take_tree_request(7), "a window the bridge didn't know publishes at once");
        assert!(!bridge.take_tree_request(7));
        drop(bridge);
    }

    /// Without KOMPOZ_ATSPI it waits for the desktop's accessibility to be turned on (org.a11y.Status), then finds
    /// the accessibility bus as the launcher says.
    pub fn atspi_bridge_follows_the_desktop() {
        let Some(bus) = TestBus::start() else { return };
        let mut launcher = Peer::new(&bus);
        assert!(launcher.own("org.a11y.Bus") && launcher.own("org.a11y.atspi.Registry"));
        let enabled = Rc::new(Cell::new(false));
        let asked = Rc::new(Cell::new(0));
        let (e, a, address) = (enabled.clone(), asked.clone(), bus.address.clone());
        launcher.answer = Some(Box::new(move |c, m| {
            let reply = match m.member.as_deref().unwrap() {
                "Get" => {
                    a.set(a.get() + 1);
                    let name = m.arg(1).and_then(Value::as_str).unwrap_or("");
                    vec![Value::variant(Value::Boolean(e.get() && name == "ScreenReaderEnabled"))]
                }
                "GetAddress" => vec![s(&address)],
                "Embed" => vec![Value::Struct(vec![s("org.a11y.atspi.Registry"), Value::path(ROOT)])],
                _ => return false,
            };
            c.reply(m, reply).unwrap();
            true
        }));
        let (notified, notify) = counter();
        let options = AtspiOptions { session_address: Some(bus.address.clone()), a11y_address: None, forced: None };
        let bridge = AtspiBridge::new("Test app", notify, options);
        assert!(launcher.serve(1000, |_| asked.get() >= 2)); // IsEnabled, ScreenReaderEnabled: both off
        launcher.serve(200, |_| false);
        assert!(!bridge.active());
        enabled.set(true); // a screen reader started
        let changes = Value::dict(
            Type::String,
            Type::Variant,
            vec![(s("ScreenReaderEnabled"), Value::variant(Value::Boolean(true)))],
        );
        let changed = Message::signal("/org/a11y/bus", "org.freedesktop.DBus.Properties", "PropertiesChanged")
            .with_body(vec![s("org.a11y.Status"), changes, Value::array(Type::String, vec![])]);
        launcher.c.send(&changed).unwrap();
        assert!(launcher.serve(3000, |_| bridge.active()));
        assert!(launcher.serve(1000, |_| notified.load(Ordering::SeqCst) > 0)); // to publish the tree
        assert!(bridge.take_tree_request(0));
        drop(bridge);

        // KOMPOZ_ATSPI=0: never.
        let (_, notify) = counter();
        let off = AtspiBridge::new("Test app", notify, AtspiOptions { forced: Some(false), ..options_for(&bus) });
        assert!(!off.listening() && !off.active());
    }

    fn options_for(bus: &TestBus) -> AtspiOptions {
        AtspiOptions {
            session_address: Some(bus.address.clone()),
            a11y_address: Some(bus.address.clone()),
            forced: None,
        }
    }

    #[allow(non_snake_case)]
    #[kompozable]
    fn Plus(clicks: Rc<Cell<i32>>) {
        Box(modifier = Modifier
            .size_wh(120.dp(), 80.dp())
            .clickable(role = Some(Role::Button), on_click = move || clicks.set(clicks.get() + 1))
            .semantics_with(false, |c| c.set_content_description("Plus")));
    }

    /// The desktop services as a platform runs them, on a host: the tree published as the bridge asks for it and as
    /// the window's focus changes, a screen reader's click performed on the host.
    pub fn desktop_services_serve_the_hosts_tree() {
        let Some(bus) = TestBus::start() else { return };
        let mut peer = Peer::new(&bus);
        assert!(peer.own("org.a11y.atspi.Registry"));
        let embedded = Rc::new(RefCell::new(None::<String>));
        let e = embedded.clone();
        peer.answer = Some(Box::new(move |c, m| {
            if m.member.as_deref() != Some("Embed") {
                return false;
            }
            *e.borrow_mut() = Some(m.arg(0).and_then(Value::fields).unwrap()[0].as_str().unwrap().to_string());
            c.reply(m, vec![Value::Struct(vec![s("org.a11y.atspi.Registry"), Value::path(ROOT)])]).unwrap();
            true
        }));
        let clicks = Rc::new(Cell::new(0));
        let c = clicks.clone();
        let host = KompozHost::new(kompozable_lambda!(move || Plus(c.clone())));
        host.set_viewport_size(IntSize::new(400, 300));
        let (woken, wake) = counter();
        let mut desktop = DesktopServices::new();
        let options = DesktopOptions {
            portal: PortalOptions { address: None, accent: true },
            atspi: AtspiOptions { forced: Some(true), ..options_for(&bus) },
            wallpaper: WallpaperOptions { config_home: PathBuf::new(), desktop: String::new(), enabled: false },
            tray: None,
        };
        desktop.start_with("Test app", wake, options);
        // The platform's loop: what the services told handled, a frame composed, the window 400 by 300 points at
        // (10, 20), a px a point.
        let mut t = 0;
        let mut frame = |desktop: &mut DesktopServices| {
            for e in desktop.take_events() {
                desktop.handled(WindowId::MAIN, &host, &e);
            }
            t += 100_000_000;
            let redraw = host.frame(t);
            desktop.composed(WindowId::MAIN, &host, redraw, t, Rect::new(10.0, 20.0, 410.0, 320.0), 1.0, "Main");
        };
        // (Connected, it wakes the loop for the tree; published, it wants no more frames.)
        assert!(peer.serve(3000, |_| {
            frame(&mut desktop);
            woken.load(Ordering::SeqCst) > 0 && !desktop.wants_frames(WindowId::MAIN)
        }));
        peer.bridge = embedded.borrow().clone().unwrap();
        peer.serve(100, |_| false);
        // The host's root, the button in it.
        let roots = peer.children(WINDOW);
        assert_eq!(roots.len(), 1, "{roots:?}");
        let root = format!("{A11Y}0/{}", roots[0]);
        assert_eq!(peer.role(&root), 39);
        let buttons = peer.children(&root);
        assert_eq!(buttons.len(), 1, "{buttons:?}");
        let plus = format!("{A11Y}0/{}", buttons[0]);
        assert_eq!(peer.role(&plus), 43);
        assert_eq!(peer.property(&plus, "org.a11y.atspi.Accessible", "Name"), "Plus");
        assert_eq!(peer.extents(&plus, 0), "10 20 120 80");
        // A screen reader's click: performed on the host.
        assert!(peer.boolean(&plus, "org.a11y.atspi.Action", "DoAction", vec![Value::Int32(0)]));
        assert!(wait_for(TIMEOUT, || {
            frame(&mut desktop);
            clicks.get() == 1
        }));
        // The window focused: the tree published again, its activation told.
        peer.heard.clear();
        desktop.handled(WindowId::MAIN, &host, &Event::FocusGained);
        assert!(desktop.wants_frames(WindowId::MAIN));
        frame(&mut desktop);
        assert!(peer.serve(1000, |p| p.heard_line("Activate  0 0 window Main")), "{:?}", peer.heard);
        // Another window (a `Window`'s host): its own frame under the application, its own tree; closed, gone.
        let second = WindowId(5);
        let other = KompozHost::new(kompozable_lambda!(move || Plus(Rc::new(Cell::new(0)))));
        other.set_viewport_size(IntSize::new(200, 100));
        assert!(desktop.wants_frames(second), "a window not yet published");
        let redraw = other.frame(t + 1);
        desktop.composed(second, &other, redraw, t + 1, Rect::new(500.0, 0.0, 700.0, 100.0), 1.0, "Second");
        assert!(!desktop.wants_frames(second));
        peer.serve(300, |_| false);
        assert_eq!(child_paths(&mut peer, ROOT), [WINDOW.to_string(), format!("{A11Y}5/window")]);
        assert_eq!(peer.property(&format!("{A11Y}5/window"), "org.a11y.atspi.Accessible", "Name"), "Second");
        assert_eq!(peer.children(&format!("{A11Y}5/window")).len(), 1);
        desktop.window_closed(second);
        assert!(peer.serve(1000, |p| p.heard_line("Destroy  0 0 window Second")), "{:?}", peer.heard);
        assert_eq!(child_paths(&mut peer, ROOT), [WINDOW.to_string()]);
        desktop.stop();
    }

    // ---- The media controls (MPRIS) ----

    /// The app's MPRIS player (kompoz-media-control's backend) on the test's bus, where the test plays the desktop's
    /// media applet (playerctl): its name owned, its properties read (the track id kept by a duration or a cover
    /// arriving, changed by a new title, artist or album: Nucleus's LinuxMediaControlNativeTest), its signals heard
    /// (PlaybackStatus, Volume, Metadata changed; Seeked once after a seek it asked for), its methods and the volume's
    /// Set told to the app as events, its introspection, an invalid name registering nothing without blocking, the
    /// name gone with stop.
    pub fn mpris_player_on_the_bus() {
        use kompoz_media_control::{MediaControlBackend, MediaControlEvent, MediaMetadata, MediaPlaybackStatus};
        use kompoz_platform::linux::media_control::Mpris;
        const NAME: &str = "org.mpris.MediaPlayer2.kompoz_metadata_test";
        const PATH: &str = "/org/mpris/MediaPlayer2";
        const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
        const PROPS: &str = "org.freedesktop.DBus.Properties";
        let Some(test_bus) = TestBus::start() else { return };
        let mut applet = test_bus.connect();
        let mpris = Mpris::new(Some(test_bus.address.clone()));

        // (an invalid name: nothing registered, at once)
        mpris.configure("org.mpris.MediaPlayer2.Music Radio", "Test Player");
        let started = Instant::now();
        assert!(!mpris.start(Arc::new(|_| {})));
        assert!(started.elapsed() < Duration::from_secs(1), "an invalid name doesn't block");

        let (sent, events) = mpsc::channel::<MediaControlEvent>();
        let sent = Mutex::new(sent);
        mpris.configure(NAME, "KompozR metadata test");
        assert!(mpris.start(Arc::new(move |e| {
            let _ = sent.lock().unwrap().send(e);
        })));
        let owned = |bus: &mut Connection| {
            bus.call_method(
                "org.freedesktop.DBus",
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "NameHasOwner",
                vec![Value::str(NAME)],
                TIMEOUT,
            )
            .unwrap()[0]
                .as_bool()
                .unwrap()
        };
        assert!(owned(&mut applet));
        let get = |bus: &mut Connection, interface: &str, name: &str| {
            bus.get_property(NAME, PATH, interface, name, TIMEOUT).unwrap()
        };
        assert_eq!(get(&mut applet, "org.mpris.MediaPlayer2", "Identity").as_str(), Some("KompozR metadata test"));
        assert_eq!(get(&mut applet, "org.mpris.MediaPlayer2", "CanRaise").as_bool(), Some(true));
        assert_eq!(get(&mut applet, PLAYER, "PlaybackStatus").as_str(), Some("Stopped"));
        assert_eq!(get(&mut applet, PLAYER, "CanSeek").as_bool(), Some(true));
        let all = applet.call_method(NAME, PATH, PROPS, "GetAll", vec![Value::str(PLAYER)], TIMEOUT).unwrap();
        assert!(all[0].get("Metadata").is_some() && all[0].get("Position").is_some(), "{all:?}");

        // (the track id: Nucleus's metadata test, the Metadata property read as playerctl reads it)
        let publish = |bus: &mut Connection, m: &MediaMetadata| {
            mpris.set_metadata(m);
            get(bus, PLAYER, "Metadata")
        };
        let track =
            |v: &Value| v.get("mpris:trackid").map(|t| t.unwrap_variants().as_str().unwrap().to_string()).unwrap();
        let song = MediaMetadata {
            title: Some("Song".into()),
            artist: Some("Artist".into()),
            album: Some("Album".into()),
            duration: Some(180_000),
            ..Default::default()
        };
        let first = publish(&mut applet, &song);
        assert_eq!(first.get("xesam:title").map(|v| v.unwrap_variants().clone()), Some(Value::str("Song")));
        assert_eq!(
            first.get("xesam:artist").map(|v| v.unwrap_variants().clone()),
            Some(Value::array(Type::String, vec![Value::str("Artist")]))
        );
        assert_eq!(track(&publish(&mut applet, &song)), track(&first));
        let updated = publish(&mut applet, &MediaMetadata { duration: Some(180_001), ..song.clone() });
        assert_eq!(track(&updated), track(&first));
        assert_eq!(updated.get("mpris:length").map(|v| v.unwrap_variants().clone()), Some(Value::Int64(180_001_000)));
        let art =
            publish(&mut applet, &MediaMetadata { cover_url: Some("file:///tmp/cover.jpg".into()), ..song.clone() });
        assert_eq!(track(&art), track(&first));
        assert_eq!(
            art.get("mpris:artUrl").map(|v| v.unwrap_variants().clone()),
            Some(Value::str("file:///tmp/cover.jpg"))
        );
        for next in [
            MediaMetadata { title: Some("Next".into()), ..song.clone() },
            MediaMetadata { artist: Some("Other".into()), ..song.clone() },
            MediaMetadata { album: Some("Other".into()), ..song.clone() },
        ] {
            let before = track(&publish(&mut applet, &song));
            assert_ne!(before, track(&publish(&mut applet, &next)));
        }

        // (signals, as an applet hears them)
        applet.add_match(&MatchRule::signal().interface(PROPS).member("PropertiesChanged")).unwrap();
        applet.add_match(&MatchRule::signal().interface(PLAYER).member("Seeked")).unwrap();
        let heard = |bus: &mut Connection, want: &dyn Fn(&Message) -> bool| {
            let start = Instant::now();
            while start.elapsed() < TIMEOUT {
                if let Some(m) = bus.read(Some(Duration::from_millis(100)), None).unwrap()
                    && m.kind == MessageType::Signal
                    && want(&m)
                {
                    return m;
                }
            }
            panic!("no such signal heard");
        };
        mpris.set_playback_state(MediaPlaybackStatus::PLAYING, Some(0));
        let changed = heard(&mut applet, &|m| m.is_signal(PROPS, "PropertiesChanged"));
        assert_eq!(changed.arg(0).and_then(Value::as_str), Some(PLAYER));
        assert_eq!(
            changed.arg(1).unwrap().get("PlaybackStatus").map(|v| v.unwrap_variants().clone()),
            Some(Value::str("Playing"))
        );
        mpris.set_volume(0.5);
        let changed = heard(&mut applet, &|m| m.is_signal(PROPS, "PropertiesChanged"));
        assert_eq!(
            changed.arg(1).unwrap().get("Volume").map(|v| v.unwrap_variants().clone()),
            Some(Value::Double(0.5))
        );
        assert_eq!(get(&mut applet, PLAYER, "Volume"), Value::Double(0.5));

        // (methods: told to the app; a seek it asked for answered by the next position with Seeked)
        let call = |bus: &mut Connection, interface: &str, member: &str, args: Vec<Value>| {
            bus.call_method(NAME, PATH, interface, member, args, TIMEOUT).unwrap();
        };
        let next_event = || events.recv_timeout(TIMEOUT).expect("an event");
        call(&mut applet, PLAYER, "PlayPause", vec![]);
        assert_eq!(next_event(), MediaControlEvent::Toggle);
        for (member, event) in [
            ("Play", MediaControlEvent::Play),
            ("Pause", MediaControlEvent::Pause),
            ("Stop", MediaControlEvent::Stop),
            ("Next", MediaControlEvent::Next),
            ("Previous", MediaControlEvent::Previous),
        ] {
            call(&mut applet, PLAYER, member, vec![]);
            assert_eq!(next_event(), event);
        }
        call(&mut applet, "org.mpris.MediaPlayer2", "Raise", vec![]);
        assert_eq!(next_event(), MediaControlEvent::Raise);
        call(&mut applet, "org.mpris.MediaPlayer2", "Quit", vec![]);
        assert_eq!(next_event(), MediaControlEvent::Quit);
        call(&mut applet, PLAYER, "OpenUri", vec![Value::str("file:///tmp/a.mp3")]);
        assert_eq!(next_event(), MediaControlEvent::OpenUri { uri: "file:///tmp/a.mp3".into() });
        call(
            &mut applet,
            PROPS,
            "Set",
            vec![Value::str(PLAYER), Value::str("Volume"), Value::variant(Value::Double(0.25))],
        );
        assert_eq!(next_event(), MediaControlEvent::SetVolume { volume: 0.25 });
        call(&mut applet, PLAYER, "Seek", vec![Value::Int64(5_000_000)]);
        assert_eq!(next_event(), MediaControlEvent::SeekBy { offset_ms: 5000 });
        mpris.set_playback_state(MediaPlaybackStatus::PLAYING, Some(5_000));
        let seeked = heard(&mut applet, &|m| m.is_signal(PLAYER, "Seeked"));
        assert_eq!(seeked.arg(0).and_then(Value::as_i64), Some(5_000_000));
        let track_id = track(&get(&mut applet, PLAYER, "Metadata"));
        call(&mut applet, PLAYER, "SetPosition", vec![Value::path(track_id), Value::Int64(2_500_000)]);
        assert_eq!(next_event(), MediaControlEvent::SetPosition { position_ms: 2500 });
        let position = get(&mut applet, PLAYER, "Position").as_i64().unwrap();
        assert!((5_000_000..6_000_000).contains(&position), "{position}");
        assert!(events.try_recv().is_err(), "nothing else told");

        // (introspection, as d-feet and gdbus read it)
        let xml = applet
            .call_method(NAME, "/", "org.freedesktop.DBus.Introspectable", "Introspect", vec![], TIMEOUT)
            .unwrap();
        assert!(xml[0].as_str().unwrap().contains("<node name=\"org\"/>"));
        let xml = applet
            .call_method(NAME, PATH, "org.freedesktop.DBus.Introspectable", "Introspect", vec![], TIMEOUT)
            .unwrap();
        assert!(xml[0].as_str().unwrap().contains("org.mpris.MediaPlayer2.Player"));
        let error = applet.call_method(NAME, PATH, PLAYER, "Fly", vec![], TIMEOUT).unwrap_err();
        assert_eq!(error.remote_name(), Some("org.freedesktop.DBus.Error.UnknownMethod"));

        // (stopped: the name goes)
        mpris.stop();
        assert!(wait_for(TIMEOUT, || !owned(&mut applet)));
        // (and started again: back with what it shows)
        assert!(mpris.start(Arc::new(|_| {})));
        assert_eq!(get(&mut applet, PLAYER, "PlaybackStatus").as_str(), Some("Playing"));
        mpris.stop();
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    {
        let tests: &[(&str, fn())] = &[
            ("connections_call_serve_and_hear", linux::connections_call_serve_and_hear),
            ("connections_fail_as_they_should", linux::connections_fail_as_they_should),
            ("portal_settings_are_read_and_followed", linux::portal_settings_are_read_and_followed),
            ("desktop_services_tell_the_app", linux::desktop_services_tell_the_app),
            ("atspi_bridge_serves_the_tree", linux::atspi_bridge_serves_the_tree),
            ("atspi_bridge_serves_every_window", linux::atspi_bridge_serves_every_window),
            ("atspi_bridge_follows_the_desktop", linux::atspi_bridge_follows_the_desktop),
            ("desktop_services_serve_the_hosts_tree", linux::desktop_services_serve_the_hosts_tree),
            ("tray_icons_and_notifications_on_the_bus", linux::tray_icons_and_notifications_on_the_bus),
            ("window_menus_on_a_global_menu", linux::window_menus_on_a_global_menu),
            (
                "file_chooser_asks_the_portal_then_zenity_and_kdialog",
                linux::file_chooser_asks_the_portal_then_zenity_and_kdialog,
            ),
            ("mpris_player_on_the_bus", linux::mpris_player_on_the_bus),
            ("polkit_is_asked", linux::polkit_is_asked),
            ("feedbackd_vibrates", linux::feedbackd_vibrates),
            ("secret_service_keeps_secrets", linux::secret_service_keeps_secrets),
            ("the_desktops_secret_service", linux::the_desktops_secret_service),
            ("a_single_instance_hears_later_launches", linux::a_single_instance_hears_later_launches),
            ("app_notifications_on_the_bus", linux::app_notifications_on_the_bus),
            ("the_file_manager_shows_items", linux::the_file_manager_shows_items),
        ];
        let filters: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
        let mut failed = 0;
        for (name, test) in tests {
            if !filters.is_empty() && !filters.iter().any(|f| name.contains(f.as_str())) {
                continue;
            }
            let ok = std::panic::catch_unwind(test).is_ok();
            failed += usize::from(!ok);
            println!("{} {name}", if ok { "ok    " } else { "FAILED" });
        }
        if failed > 0 {
            std::process::exit(1);
        }
    }
}
