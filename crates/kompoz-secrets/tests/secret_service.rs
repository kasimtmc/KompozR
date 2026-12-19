//! The secret store's Linux backend (the Secret Service, through KompozR's own D-Bus client) on a D-Bus of the
//! test's own, where the test plays the Secret Service: items kept, read, replaced and deleted, a locked collection
//! unlocked by its prompt, a missing default collection made, prompts dismissed and cancelled; and the desktop's own
//! Secret Service where it runs unlocked (a test-only secret kept and deleted). One thread, in sequence.
//!
//! Without dbus-daemon they are skipped, unless `KOMPOZ_DBUS_REQUIRED=1` (CI) makes that a failure.

#[cfg(target_os = "linux")]
mod linux {
    use kompoz_platform_sys::linux::dbus::testing::{TIMEOUT, TestBus, wait_for};
    use kompoz_platform_sys::linux::dbus::{Connection, Message, MessageType, Type, Value};
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread::JoinHandle;
    use std::time::Duration;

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
        use kompoz_secrets::linux::{SCHEMA, SecretService};
        use kompoz_secrets::{SecretBackend, SecretCancel, SecretStoreError};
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
        use kompoz_secrets::linux::SecretService;
        use kompoz_secrets::{SecretBackend, SecretCancel, SecretStoreError};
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
}

fn main() {
    #[cfg(target_os = "linux")]
    kompoz_platform_sys::linux::dbus::testing::run_tests(&[
        ("secret_service_keeps_secrets", linux::secret_service_keeps_secrets),
        ("the_desktops_secret_service", linux::the_desktops_secret_service),
    ]);
}
