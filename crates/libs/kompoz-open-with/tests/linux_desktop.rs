//! "Open with" on Linux against a desktop of the test's own: XDG directories of its own (apps that are shell scripts
//! writing what they were started with, mimeapps.list files), a terminal of its own, and a dbus-daemon of its own
//! (nothing of the desktop's touched) where the test plays a D-Bus activated app (`org.freedesktop.Application`) and
//! the desktop portal's app chooser (`org.freedesktop.portal.OpenURI.OpenFile` with `ask`, the file passed as a
//! descriptor). Without dbus-daemon the D-Bus parts are skipped, unless `KOMPOZ_DBUS_REQUIRED=1` (CI) makes that a
//! failure.

#![cfg(target_os = "linux")]

use kompoz_open_with::linux::DesktopApps;
use kompoz_open_with::mimeapps::XdgDirs;
use kompoz_open_with::{AppIcon, OpenWithBackend, OpenWithError, OpenWithFeature};
use kompoz_platform_sys::linux::dbus::testing::{TIMEOUT, TestBus, wait_for};
use kompoz_platform_sys::linux::dbus::{Connection, Message, MessageType, Value};
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "kompoz-open-with-it-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    fn write(&self, rel: &str, text: &str) -> PathBuf {
        let p = self.0.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }

    /// A shell script that writes its arguments, one a line, then `---`, to `out` (appended: each start). A start is
    /// written apart, then appended by one `cat` (one write), so two starts at once (`%f`) don't interleave.
    fn script(&self, rel: &str, out: &Path) -> PathBuf {
        let p = self.write(
            rel,
            &format!(
                "#!/bin/sh\nfor a in \"$@\"; do printf '%s\\n' \"$a\"; done > '{0}.'$$\necho --- >> '{0}.'$$\n\
                 cat '{0}.'$$ >> '{0}'\nrm '{0}.'$$\n",
                out.display()
            ),
        );
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn dirs(s: &Scratch) -> XdgDirs {
    XdgDirs {
        config_home: s.0.join("config"),
        config_dirs: vec![],
        data_home: s.0.join("data"),
        data_dirs: vec![s.0.join("sys")],
        desktops: vec!["KDE".into()],
    }
}

/// What `out` says once it has `starts` starts (`---` lines).
fn starts(out: &Path, starts: usize) -> String {
    assert!(
        wait_for(TIMEOUT, || std::fs::read_to_string(out).is_ok_and(|t| t.matches("---\n").count() >= starts)),
        "the app wasn't started {starts} times: {:?}",
        std::fs::read_to_string(out)
    );
    std::fs::read_to_string(out).unwrap()
}

#[test]
fn apps_are_listed_started_with_the_files_and_made_default() {
    let s = Scratch::new("apps");
    let out = s.0.join("started.txt");
    let editor = s.script("bin/editor", &out);
    let viewer = s.script("bin/viewer", &out);
    s.script("bin/xdg-terminal-exec", &out);
    s.write(
        "sys/applications/editor.desktop",
        &format!(
            "[Desktop Entry]\nType=Application\nName=Editor\nName[tr]=Düzenleyici\nIcon=accessories-text-editor\n\
             Exec=\"{}\" --new %F\nMimeType=text/plain;\n",
            editor.display()
        ),
    );
    s.write(
        "sys/applications/viewer.desktop",
        &format!("[Desktop Entry]\nType=Application\nName=Viewer\nIcon={}/viewer.png\nExec=viewer --one=%f\nMimeType=text/x-csrc;\n", s.0.display()),
    );
    s.write(
        "sys/applications/term.desktop",
        "[Desktop Entry]\nType=Application\nName=Top\nExec=top -p %f\nTerminal=true\nMimeType=text/plain;\n",
    );
    let _ = viewer;
    let backend = DesktopApps::at(
        dirs(&s),
        None,
        kompoz_open_with::desktop_entry::EntryLocale::parse("tr_TR.UTF-8"),
        vec![s.0.join("bin")],
    );
    assert!(backend.is_available(OpenWithFeature::AppsFor) && backend.is_available(OpenWithFeature::SetDefault));
    assert!(!backend.is_available(OpenWithFeature::ChooseApp), "no bus: no portal");

    // a C source: its own app, then its parent's (text/plain), the first the default
    let apps = backend.apps_for(None, "text/x-csrc").unwrap();
    let ids: Vec<&str> = apps.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["viewer.desktop", "editor.desktop", "term.desktop"]);
    assert!(apps[0].is_default && !apps[1].is_default);
    assert_eq!(apps[1].name, "Düzenleyici");
    assert_eq!(apps[1].icon, Some(AppIcon::Named("accessories-text-editor".into())));
    assert_eq!(apps[0].icon, Some(AppIcon::File(s.0.join("viewer.png"))));

    // %F: one start with both files; %f: one start per file; Terminal=true: in the terminal found
    let a = s.write("a b.c", "int main;");
    let b = s.write("b.c", "");
    backend.open_with("editor.desktop", &[a.clone(), b.clone()], &[]).unwrap();
    let text = starts(&out, 1);
    assert_eq!(text, format!("--new\n{}\n{}\n---\n", a.display(), b.display()));
    std::fs::remove_file(&out).unwrap();
    backend.open_with("viewer.desktop", &[a.clone(), b.clone()], &[]).unwrap();
    let text = starts(&out, 2);
    assert!(
        text.contains(&format!("--one={}\n---\n", a.display()))
            && text.contains(&format!("--one={}\n---\n", b.display())),
        "one start per file: {text:?}"
    );
    std::fs::remove_file(&out).unwrap();
    backend.open_with("term.desktop", std::slice::from_ref(&a), &[]).unwrap();
    assert_eq!(starts(&out, 1), format!("top\n-p\n{}\n---\n", a.display()));
    assert_eq!(
        backend.open_with("nothing.desktop", std::slice::from_ref(&a), &[]),
        Err(OpenWithError::NoSuchApp("nothing.desktop".into()))
    );

    // "make default": the user's list written, the editor now first
    backend.set_default_app("editor.desktop", "text/x-csrc").unwrap();
    let list = std::fs::read_to_string(s.0.join("config/mimeapps.list")).unwrap();
    assert!(list.contains("[Default Applications]\ntext/x-csrc=editor.desktop;\n"), "{list}");
    let apps = backend.apps_for(None, "text/x-csrc").unwrap();
    assert_eq!((apps[0].id.as_str(), apps[0].is_default), ("editor.desktop", true));
    assert_eq!(
        backend.set_default_app("nothing.desktop", "text/plain"),
        Err(OpenWithError::NoSuchApp("nothing.desktop".into()))
    );

    // sandboxed: none of it, but the portal's dialog
    let sandboxed = backend.clone().sandboxed(true);
    assert!(!sandboxed.is_available(OpenWithFeature::AppsFor) && !sandboxed.is_available(OpenWithFeature::SetDefault));
    assert_eq!(sandboxed.apps_for(None, "text/plain"), Err(OpenWithError::Unsupported));
}

/// Serves `name` on the bus: each call to it handed to `serve` (which may reply), until `stop` is said.
fn serve(
    bus: &TestBus,
    name: &str,
    serve: impl Fn(&mut Connection, &Message) -> bool + Send + 'static,
) -> mpsc::Sender<()> {
    let mut c = bus.connect();
    assert_eq!(c.request_name(name, 4).unwrap(), 1);
    let (stop, stopped) = mpsc::channel();
    std::thread::spawn(move || {
        while stopped.try_recv().is_err() {
            match c.read(Some(std::time::Duration::from_millis(50)), None) {
                Ok(Some(m)) if m.kind == MessageType::MethodCall => {
                    if !c.answer_peer(&m).unwrap_or(false) && !serve(&mut c, &m) {
                        break;
                    }
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
    });
    stop
}

#[test]
fn a_dbus_activatable_app_is_asked_over_dbus() {
    let Some(bus) = TestBus::start() else { return };
    let s = Scratch::new("dbus");
    s.write(
        "sys/applications/org.example.Viewer.desktop",
        "[Desktop Entry]\nType=Application\nName=Viewer\nDBusActivatable=true\nMimeType=image/png;\n",
    );
    let (tx, rx) = mpsc::channel();
    let stop = serve(&bus, "org.example.Viewer", move |c, m| {
        let uris: Vec<String> = m
            .arg(0)
            .and_then(Value::items)
            .unwrap_or_default()
            .iter()
            .filter_map(|u| u.as_str().map(str::to_string))
            .collect();
        let _ = tx.send((m.path.clone(), m.interface.clone(), m.member.clone(), uris));
        c.reply(m, vec![]).is_ok()
    });
    let backend = DesktopApps::at(dirs(&s), Some(bus.address.clone()), None, vec![]);
    let png = s.write("a b.png", "");
    backend.open_with("org.example.Viewer.desktop", std::slice::from_ref(&png), &[]).unwrap();
    let (path, interface, member, uris) = rx.recv_timeout(TIMEOUT).unwrap();
    assert_eq!(
        (path.as_deref(), interface.as_deref(), member.as_deref()),
        (Some("/org/example/Viewer"), Some("org.freedesktop.Application"), Some("Open"))
    );
    assert_eq!(uris, [format!("file://{}", png.display()).replace(' ', "%20")]);
    let _ = stop.send(());
}

#[test]
fn the_portals_chooser_is_asked_with_the_file() {
    let Some(bus) = TestBus::start() else { return };
    let s = Scratch::new("portal");
    let file = s.write("photo.jpg", "the photo's bytes");
    let (tx, rx) = mpsc::channel();
    let answers = std::sync::Mutex::new(vec![1u32, 0u32]);
    let stop = serve(&bus, "org.freedesktop.portal.Desktop", move |c, m| match m.member.as_deref() {
        Some("Get") => c.reply(m, vec![Value::variant(Value::Uint32(4))]).is_ok(),
        Some("OpenFile") => {
            let mut fds = c.take_fds(m);
            let mut text = String::new();
            if let Some(fd) = fds.pop() {
                std::fs::File::from(fd).read_to_string(&mut text).unwrap();
            }
            let options = m.arg(2).cloned().unwrap();
            let ask = options.get("ask").map(Value::unwrap_variants).and_then(Value::as_bool);
            let token = options
                .get("handle_token")
                .map(Value::unwrap_variants)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let sender = m.sender.clone().unwrap_or_default().trim_start_matches(':').replace('.', "_");
            let handle = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
            let _ = tx.send((text, ask, m.arg(1).cloned()));
            let ok = c.reply(m, vec![Value::path(handle.as_str())]).is_ok();
            let code = answers.lock().unwrap().pop().unwrap_or(2);
            let mut response = Message::signal(&handle, "org.freedesktop.portal.Request", "Response")
                .with_body(vec![Value::Uint32(code), Value::empty_properties()]);
            response.destination = m.sender.clone();
            ok && c.send(&response).is_ok()
        }
        _ => c.reply_error(m, "org.freedesktop.DBus.Error.UnknownMethod", "no").is_ok(),
    });
    let backend = DesktopApps::at(dirs(&s), Some(bus.address.clone()), None, vec![]);
    assert!(backend.is_available(OpenWithFeature::ChooseApp));
    // chosen, then cancelled
    assert_eq!(backend.choose_app_for(&file, "image/jpeg"), Ok(()));
    let (text, ask, fd) = rx.recv_timeout(TIMEOUT).unwrap();
    assert_eq!((text.as_str(), ask, fd), ("the photo's bytes", Some(true), Some(Value::UnixFd(0))));
    assert_eq!(backend.choose_app_for(&file, "image/jpeg"), Err(OpenWithError::Cancelled));
    let _ = stop.send(());
}
