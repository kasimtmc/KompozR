//! The file manager service (`org.freedesktop.FileManager1`, through KompozR's own D-Bus client) on a D-Bus of the
//! test's own, where the test plays the apps that ask for "show in folder", another file manager, and the desktop's
//! bus starting the app by its service file (this test's program started again, as the app).
//!
//! Without dbus-daemon it is skipped, unless `KOMPOZ_DBUS_REQUIRED=1` (CI) makes that a failure.

#[cfg(target_os = "linux")]
mod linux {
    use kompoz_file_manager_service::linux::SessionBus;
    use kompoz_file_manager_service::{
        FILE_MANAGER_INTERFACE, FILE_MANAGER_NAME, FILE_MANAGER_PATH, FileManagerRequest, FileManagerRequestKind,
        FileManagerServiceBackend, FileManagerServiceError, dbus_service_file, service_file_name,
    };
    use kompoz_platform_sys::linux::dbus::testing::{TIMEOUT, TestBus, wait_for};
    use kompoz_platform_sys::linux::dbus::{Connection, Type, Value};
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc;

    fn uris(list: &[&str]) -> Value {
        Value::array(Type::String, list.iter().map(|u| Value::str(*u)).collect())
    }

    fn has_owner(bus: &mut Connection) -> bool {
        let answer = bus
            .call_method(
                "org.freedesktop.DBus",
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "NameHasOwner",
                vec![Value::str(FILE_MANAGER_NAME)],
                TIMEOUT,
            )
            .unwrap();
        answer[0].as_bool().unwrap()
    }

    /// "Show in folder" and the others: each answered at once and heard with its URIs and token, Introspect and Ping
    /// answered, a wrong object or call refused; the name given back as the service is dropped.
    pub fn requests_are_heard() {
        let Some(bus) = TestBus::start() else { return };
        let mut app = bus.connect();
        let (heard, hear) = mpsc::channel();
        kompoz_file_manager_service::set_file_manager_service_backend(Some(std::sync::Arc::new(SessionBus::at(
            &bus.address,
        ))));
        assert!(kompoz_file_manager_service::is_file_manager_service_available());
        let server = kompoz_file_manager_service::serve_file_manager(false, move |r| heard.send(r).unwrap()).unwrap();
        assert!(server.is_serving());
        let call = |app: &mut Connection, member: &str, body: Vec<Value>| {
            app.call_method(FILE_MANAGER_NAME, FILE_MANAGER_PATH, FILE_MANAGER_INTERFACE, member, body, TIMEOUT)
        };
        call(&mut app, "ShowItems", vec![uris(&["file:///home/me/My%20Files/a.txt"]), Value::str("kwin-7_TIME9")])
            .unwrap();
        let r = hear.recv_timeout(TIMEOUT).unwrap();
        assert_eq!(r.kind, FileManagerRequestKind::ShowItems);
        assert_eq!(r.paths(), [PathBuf::from("/home/me/My Files/a.txt")]);
        assert_eq!(r.activation_token.as_deref(), Some("kwin-7_TIME9"));
        call(&mut app, "ShowFolders", vec![uris(&["file:///tmp", "smb://nas/share"]), Value::str("")]).unwrap();
        let r = hear.recv_timeout(TIMEOUT).unwrap();
        assert_eq!((r.kind, r.uris.len(), r.paths().len()), (FileManagerRequestKind::ShowFolders, 2, 1));
        call(&mut app, "ShowItemProperties", vec![uris(&["file:///etc/hosts"]), Value::str("")]).unwrap();
        assert_eq!(hear.recv_timeout(TIMEOUT).unwrap().kind, FileManagerRequestKind::ShowItemProperties);
        let xml = app
            .call_method(
                FILE_MANAGER_NAME,
                FILE_MANAGER_PATH,
                "org.freedesktop.DBus.Introspectable",
                "Introspect",
                Vec::new(),
                TIMEOUT,
            )
            .unwrap();
        assert!(xml[0].as_str().unwrap().contains("<method name=\"ShowItemProperties\">"));
        app.call_method(FILE_MANAGER_NAME, FILE_MANAGER_PATH, "org.freedesktop.DBus.Peer", "Ping", Vec::new(), TIMEOUT)
            .unwrap();
        assert!(call(&mut app, "ShowItems", vec![uris(&["file:///x"])]).is_err(), "no startup id");
        assert!(call(&mut app, "Quit", Vec::new()).is_err());
        assert!(
            app.call_method(
                FILE_MANAGER_NAME,
                "/elsewhere",
                FILE_MANAGER_INTERFACE,
                "ShowFolders",
                Vec::new(),
                TIMEOUT
            )
            .is_err()
        );
        assert!(hear.try_recv().is_err(), "nothing else heard");
        assert!(has_owner(&mut app));
        drop(server);
        assert!(wait_for(TIMEOUT, || !has_owner(&mut app)), "the name given back");
    }

    /// Another file manager's name: kept where it doesn't allow it to be taken (or replacing wasn't asked), taken
    /// where it does; and the service ends as another takes the name from it.
    pub fn the_name_is_shared_fairly() {
        let Some(bus) = TestBus::start() else { return };
        let mut other = bus.connect();
        // (DO_NOT_QUEUE, no ALLOW_REPLACEMENT)
        assert_eq!(other.request_name(FILE_MANAGER_NAME, 4).unwrap(), 1);
        let nothing = || Box::new(|_: FileManagerRequest| {});
        assert_eq!(
            SessionBus::at(&bus.address).serve(false, nothing()).err(),
            Some(FileManagerServiceError::NameTaken)
        );
        assert_eq!(SessionBus::at(&bus.address).serve(true, nothing()).err(), Some(FileManagerServiceError::NameTaken));
        drop(other);
        let mut other = bus.connect();
        // (ALLOW_REPLACEMENT | DO_NOT_QUEUE)
        assert_eq!(other.request_name(FILE_MANAGER_NAME, 5).unwrap(), 1);
        assert_eq!(
            SessionBus::at(&bus.address).serve(false, nothing()).err(),
            Some(FileManagerServiceError::NameTaken)
        );
        let server = SessionBus::at(&bus.address).serve(true, nothing()).unwrap();
        assert!(server.is_serving());
        // (another takes it back: REPLACE_EXISTING, the service allowed it)
        assert_eq!(other.request_name(FILE_MANAGER_NAME, 2 | 4).unwrap(), 1);
        assert!(wait_for(TIMEOUT, || !server.is_serving()), "the service ended as it lost the name");
    }

    /// The app started by the bus for a request (its service file, `dbus_service_file`, in the bus's services folder:
    /// this program started again as the app), which serves and hears the request it was started for.
    pub fn the_bus_starts_the_app_for_a_request() {
        let Some(probe) = TestBus::start() else { return };
        drop(probe);
        let dir = std::env::temp_dir().join(format!("kompoz-file-manager-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("services")).unwrap();
        let heard = dir.join("heard.txt");
        let exe = std::env::current_exe().unwrap();
        let exec = format!("{} --activated-file-manager {}", exe.display(), heard.display());
        let file = dir.join("services").join(service_file_name("dev.kompozr.test"));
        std::fs::write(&file, dbus_service_file(&exec)).unwrap();
        let mut daemon = ActivatingBus::start(&dir);
        let mut app = daemon.connect();
        app.call_method(
            FILE_MANAGER_NAME,
            FILE_MANAGER_PATH,
            FILE_MANAGER_INTERFACE,
            "ShowItems",
            vec![uris(&["file:///srv/photos/dune.jpg"]), Value::str("x11_TIME3")],
            std::time::Duration::from_secs(20),
        )
        .unwrap();
        assert!(wait_for(TIMEOUT, || heard.is_file()), "the started app heard it");
        assert_eq!(std::fs::read_to_string(&heard).unwrap(), "ShowItems /srv/photos/dune.jpg x11_TIME3\n");
        daemon.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A dbus-daemon of the test's own that starts services from `dir/services` (the testing bus doesn't).
    struct ActivatingBus {
        child: Child,
        address: String,
    }

    impl ActivatingBus {
        fn start(dir: &std::path::Path) -> ActivatingBus {
            let address = format!("unix:abstract=kompoz-fm-tests-{}", std::process::id());
            let config = dir.join("bus.conf");
            std::fs::write(
                &config,
                format!(
                    "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-BUS Bus Configuration 1.0//EN\" \
                     \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\n\
                     <busconfig><type>session</type><listen>{address}</listen><auth>EXTERNAL</auth>\
                     <servicedir>{}</servicedir>\
                     <policy context=\"default\"><allow send_destination=\"*\"/><allow receive_sender=\"*\"/><allow own=\"*\"/></policy></busconfig>\n",
                    dir.join("services").display()
                ),
            )
            .unwrap();
            let child = Command::new("dbus-daemon")
                .arg(format!("--config-file={}", config.display()))
                .args(["--nofork", "--nopidfile"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            ActivatingBus { child, address }
        }

        fn connect(&self) -> Connection {
            let start = std::time::Instant::now();
            loop {
                match Connection::open(&self.address) {
                    Ok(c) => return c,
                    Err(e) if start.elapsed() > TIMEOUT => panic!("the bus doesn't answer: {e}"),
                    Err(_) => std::thread::sleep(std::time::Duration::from_millis(20)),
                }
            }
        }

        fn stop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    impl Drop for ActivatingBus {
        fn drop(&mut self) {
            self.stop();
        }
    }

    /// This program as the app the bus started: it serves, writes the first request it hears to `heard`, and ends.
    pub fn run_as_activated_app(heard: &str) {
        let address = std::env::var("DBUS_STARTER_ADDRESS").expect("started by the bus");
        let (tell, told) = mpsc::channel();
        let server = SessionBus::at(&address)
            .serve(false, Box::new(move |r: FileManagerRequest| tell.send(r).unwrap()))
            .unwrap();
        let r = told.recv_timeout(TIMEOUT).unwrap();
        let line = format!(
            "{:?} {} {}\n",
            r.kind,
            r.paths().iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(","),
            r.activation_token.unwrap_or_default()
        );
        std::fs::write(format!("{heard}.part"), line).unwrap();
        std::fs::rename(format!("{heard}.part"), heard).unwrap();
        drop(server);
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    {
        let args: Vec<String> = std::env::args().collect();
        if let Some(i) = args.iter().position(|a| a == "--activated-file-manager") {
            linux::run_as_activated_app(&args[i + 1]);
            return;
        }
        kompoz_test_runner::run(&[
            ("requests_are_heard", linux::requests_are_heard),
            ("the_name_is_shared_fairly", linux::the_name_is_shared_fairly),
            ("the_bus_starts_the_app_for_a_request", linux::the_bus_starts_the_app_for_a_request),
        ]);
    }
}
