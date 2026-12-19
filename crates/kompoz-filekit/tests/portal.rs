//! FileKit's dialogs on Linux, the desktop's, on a D-Bus of the test's own (a dbus-daemon started for it on an abstract
//! socket: nothing of the desktop's is touched): the FileChooser portal's OpenFile and SaveFile, where the test plays
//! the portal (the request's options, its Response on the Request's path — the token's, or an older portal's own), then
//! zenity's and kdialog's (scripts of the test's) where there is no portal. One thread, in sequence.
//!
//! Without dbus-daemon it is skipped, unless `KOMPOZ_DBUS_REQUIRED=1` (CI) makes that a failure.

#[cfg(target_os = "linux")]
mod linux {
    use kompoz_filekit::file_dialog::{FileDialogKind, FileDialogRequest, FileDialogResult, FileKitType};
    use kompoz_filekit::linux::{ChooserOptions, choose};
    use kompoz_platform_sys::linux::dbus::{Connection, Message, MessageType, Type, Value};
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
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
            let name = format!("kompoz-filekit-tests-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::SeqCst));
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
}

fn main() {
    #[cfg(target_os = "linux")]
    {
        let ok = std::panic::catch_unwind(linux::file_chooser_asks_the_portal_then_zenity_and_kdialog).is_ok();
        println!("{} file_chooser_asks_the_portal_then_zenity_and_kdialog", if ok { "ok    " } else { "FAILED" });
        if !ok {
            std::process::exit(1);
        }
    }
}
