use super::desktop_entry::{DesktopEntry, EntryLocale, file_uri, list, split_exec, unescape};
use super::mimeapps::{Apps, MimeAppsList, XdgDirs, set_default, with_default};
use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::Waker;

/// A directory of the test's own, gone when dropped.
pub(crate) struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Scratch {
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "kompoz-open-with-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    pub fn write(&self, rel: &str, text: &str) -> PathBuf {
        let p = self.0.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn block_on<T>(f: impl Future<Output = T>) -> T {
    let mut f = std::pin::pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    for _ in 0..2000 {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("no answer");
}

#[test]
fn desktop_entries_are_read_with_their_escapes_and_locales() {
    let e = DesktopEntry::parse(
        "# a comment\n[Desktop Entry]\nType=Application\nName=Viewer\nName[de]=Betrachter\nName[de_AT]=Schauer\n\
         Name[sr@latin]=Pregled\nComment=Line\\none\\sand\\ttab\\\\\nMimeType=image/png;image/x-foo\\;bar;\n\
         Name=Second\n[Desktop Action New]\nName=Not this\n",
    )
    .unwrap();
    assert_eq!(e.string("Name").as_deref(), Some("Viewer"));
    assert_eq!(e.string("Comment").as_deref(), Some("Line\none and\ttab\\"));
    let l = |s| EntryLocale::parse(s);
    assert_eq!(e.localized("Name", l("de_AT.UTF-8").as_ref()).as_deref(), Some("Schauer"));
    assert_eq!(e.localized("Name", l("de_CH").as_ref()).as_deref(), Some("Betrachter"));
    assert_eq!(e.localized("Name", l("sr_RS@latin").as_ref()).as_deref(), Some("Pregled"));
    assert_eq!(e.localized("Name", l("fr_FR").as_ref()).as_deref(), Some("Viewer"));
    assert_eq!(e.localized("Name", None).as_deref(), Some("Viewer"));
    assert_eq!(EntryLocale::parse("C.UTF-8"), None);
    assert_eq!(e.list("MimeType"), ["image/png", "image/x-foo;bar"]);
    assert!(e.declares("IMAGE/PNG") && !e.declares("image/jpeg"));
    assert!(e.is_application());
    assert_eq!(unescape("a\\qb"), "a\\qb");
    assert_eq!(list("a; b ;;c"), ["a", "b", "c"]);
    assert!(DesktopEntry::parse("[Other]\nName=x\n").is_none());
}

#[test]
fn which_desktops_an_entry_is_shown_in() {
    let shown = |text: &str, desktops: &[&str]| {
        let d: Vec<String> = desktops.iter().map(|s| s.to_string()).collect();
        DesktopEntry::parse(&format!("[Desktop Entry]\nExec=x\n{text}")).unwrap().is_shown_in(&d)
    };
    assert!(shown("", &[]));
    assert!(!shown("Hidden=true\n", &["KDE"]));
    assert!(shown("OnlyShowIn=GNOME;KDE;\n", &["KDE"]));
    assert!(shown("OnlyShowIn=GNOME;\n", &["ubuntu", "GNOME"]));
    assert!(!shown("OnlyShowIn=GNOME;\n", &["KDE"]));
    assert!(!shown("OnlyShowIn=GNOME;\n", &[]));
    assert!(!shown("NotShowIn=KDE;\n", &["KDE"]));
    assert!(shown("NotShowIn=KDE;\n", &["GNOME"]));
}

#[test]
fn exec_lines_are_split_as_the_specification_quotes_them() {
    assert_eq!(split_exec("app --flag  \"two words\" x").unwrap(), ["app", "--flag", "two words", "x"]);
    assert_eq!(
        split_exec(r#""/opt/My App/bin" "a \"q\" \$HOME \` \\ \x""#).unwrap(),
        ["/opt/My App/bin", "a \"q\" $HOME ` \\ \\x"]
    );
    assert_eq!(split_exec("\"\" a").unwrap(), ["", "a"]);
    assert!(split_exec("app \"open").is_err());
    // (the string escapes first: `\\s` in the file is a `\s`, then a space)
    let e = DesktopEntry::parse("[Desktop Entry]\nExec=sh -c \"echo\\sa\"\n").unwrap();
    assert_eq!(e.commands(&[], "", Path::new("/x.desktop")).unwrap(), [vec!["sh", "-c", "echo a"]]);
}

#[test]
fn field_codes_make_the_commands_that_open_files() {
    let files = [PathBuf::from("/home/me/a b.png"), PathBuf::from("/tmp/ç.jpg")];
    let commands = |exec: &str, files: &[PathBuf]| {
        let e = DesktopEntry::parse(&format!("[Desktop Entry]\nName=Viewer\nIcon=viewer\nExec={exec}\n")).unwrap();
        e.commands(files, "Viewer", Path::new("/usr/share/applications/viewer.desktop")).unwrap()
    };
    // %F: one command, every file
    assert_eq!(commands("viewer %F", &files), [vec!["viewer", "/home/me/a b.png", "/tmp/ç.jpg"]]);
    // %U: their URIs
    assert_eq!(commands("viewer %U", &files), [vec!["viewer", "file:///home/me/a%20b.png", "file:///tmp/%C3%A7.jpg"]]);
    // %f: one command per file
    assert_eq!(
        commands("viewer --open=%f", &files),
        [vec!["viewer", "--open=/home/me/a b.png"], vec!["viewer", "--open=/tmp/ç.jpg"]]
    );
    assert_eq!(commands("viewer %u", &files[..1]), [vec!["viewer", "file:///home/me/a%20b.png"]]);
    // %f without a file: the argument goes
    assert_eq!(commands("viewer %f", &[]), [vec!["viewer"]]);
    // %i %c %k %%, the deprecated codes left out
    assert_eq!(
        commands("viewer %i --name %c --from %k 100%% %d %m %F", &files[..1]),
        [vec![
            "viewer",
            "--icon",
            "viewer",
            "--name",
            "Viewer",
            "--from",
            "/usr/share/applications/viewer.desktop",
            "100%",
            "/home/me/a b.png"
        ]]
    );
    // no file code: the files after the arguments
    assert_eq!(commands("viewer --new", &files), [vec!["viewer", "--new", "/home/me/a b.png", "/tmp/ç.jpg"]]);
    assert_eq!(file_uri(Path::new("/a/#?%")), "file:///a/%23%3F%25");
}

/// Two data directories and a config directory: apps, lists, a hidden app, a desktop-specific list.
fn desktop() -> (Scratch, XdgDirs) {
    let s = Scratch::new("xdg");
    let app = |name: &str, mime: &str, more: &str| {
        format!("[Desktop Entry]\nType=Application\nName={name}\nExec={name} %F\nIcon={name}\nMimeType={mime}\n{more}")
    };
    // the user's apps
    s.write("data/applications/mine.desktop", &app("Mine", "text/plain;", ""));
    s.write("data/applications/hidden-sys.desktop", "[Desktop Entry]\nHidden=true\n");
    // the system's, in a vendor subdirectory too
    s.write("sys/applications/editor.desktop", &app("Editor", "text/plain;text/x-csrc;", ""));
    s.write("sys/applications/viewer.desktop", &app("Viewer", "image/png;", ""));
    s.write("sys/applications/hidden-sys.desktop", &app("Masked", "text/plain;", ""));
    s.write("sys/applications/kde/kate.desktop", &app("Kate", "text/plain;", "OnlyShowIn=KDE;\n"));
    s.write("sys/applications/gedit.desktop", &app("Gedit", "text/plain;", "OnlyShowIn=GNOME;\n"));
    s.write("sys/applications/nothere.desktop", &app("NotHere", "text/plain;", "TryExec=/no/such/program\n"));
    s.write("sys/applications/ide.desktop", &app("Ide", "text/x-csrc;", ""));
    s.write("sys/applications/link.desktop", "[Desktop Entry]\nType=Link\nURL=https://x\nMimeType=text/plain;\n");
    // the system's list: the editor the default of text, the IDE's C association removed below it
    s.write(
        "sys/applications/mimeapps.list",
        "[Default Applications]\ntext/plain=missing.desktop;editor.desktop;\n[Added Associations]\nimage/png=editor.desktop;\n",
    );
    s.write("etc/mimeapps.list", "[Removed Associations]\ntext/x-csrc=ide.desktop;\n");
    // KDE's own list, before the plain one
    s.write("etc/kde-mimeapps.list", "[Added Associations]\ntext/plain=kde-kate.desktop;\n");
    let dirs = XdgDirs {
        config_home: s.0.join("config"),
        config_dirs: vec![s.0.join("etc")],
        data_home: s.0.join("data"),
        data_dirs: vec![s.0.join("sys")],
        desktops: vec!["KDE".into()],
    };
    (s, dirs)
}

fn ids(apps: &[&mimeapps::DesktopApp]) -> Vec<String> {
    apps.iter().map(|a| a.id.clone()).collect()
}

#[test]
fn a_types_apps_are_its_lists_and_desktop_files() {
    let (_s, dirs) = desktop();
    let apps = Apps::scan(&dirs, &[]);
    // ids from the paths; the hidden user entry masks the system's; not for KDE, without TryExec, a link: out
    assert!(apps.get("kde-kate.desktop").is_some());
    for gone in ["hidden-sys.desktop", "gedit.desktop", "nothere.desktop", "link.desktop"] {
        assert!(apps.get(gone).is_none(), "{gone}");
    }
    let types = |t: &[&str]| t.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let (all, default) = apps.for_types(&types(&["text/plain"]));
    assert_eq!(default.map(|d| d.id.as_str()), Some("editor.desktop"));
    // the default first, then KDE's added one, then the desktop files (the user's, then the system's)
    assert_eq!(ids(&all), ["editor.desktop", "kde-kate.desktop", "mine.desktop"]);
    // a C source: the IDE removed by a list above it, its parent's apps after its own
    let (all, default) = apps.for_types(&types(&["text/x-csrc", "text/plain"]));
    assert_eq!(default.map(|d| d.id.as_str()), Some("editor.desktop"));
    assert_eq!(ids(&all), ["editor.desktop", "kde-kate.desktop", "mine.desktop"]);
    // an added association; no default listed: the first associated
    let (all, default) = apps.for_types(&types(&["image/png"]));
    assert_eq!(ids(&all), ["editor.desktop", "viewer.desktop"]);
    assert_eq!(default.map(|d| d.id.as_str()), Some("editor.desktop"));
    assert!(apps.for_types(&types(&["audio/flac"])).0.is_empty());
}

#[test]
fn make_default_writes_the_users_list_as_glib_does() {
    let text = "# mine\n[Added Associations]\ntext/plain=a.desktop;b.desktop;\n\n[Removed Associations]\n\
                text/plain=b.desktop;c.desktop;\nimage/png=x.desktop;\n";
    let out = with_default(text, "b.desktop", "text/plain");
    let l = MimeAppsList::parse(&out);
    assert_eq!(l.defaults["text/plain"], ["b.desktop"]);
    assert_eq!(l.added["text/plain"], ["b.desktop", "a.desktop"]);
    assert_eq!(l.removed["text/plain"], ["c.desktop"]);
    assert_eq!(l.removed["image/png"], ["x.desktop"]);
    assert!(out.starts_with("# mine\n[Added Associations]\n"));
    // its only removal taken out: the key goes
    let out = with_default(&out, "c.desktop", "text/plain");
    assert!(!MimeAppsList::parse(&out).removed.contains_key("text/plain"));
    assert_eq!(
        with_default("", "v.desktop", "image/png"),
        "[Default Applications]\nimage/png=v.desktop;\n\n[Added Associations]\nimage/png=v.desktop;\n"
    );

    let (_s, dirs) = desktop();
    set_default(&dirs, "viewer.desktop", "text/plain").unwrap();
    let apps = Apps::scan(&dirs, &[]);
    let (all, default) = apps.for_types(&["text/plain".to_string()]);
    assert_eq!(default.map(|d| d.id.as_str()), Some("viewer.desktop"));
    assert_eq!(all[0].id, "viewer.desktop");
}

#[test]
fn androids_lists_and_icons_cross_jni() {
    let apps = android::decode_apps(b"com.a/.View\0Viewer\x000\0com.b/com.b.Main\0Gallery\x001\0");
    assert_eq!(apps.len(), 2);
    assert_eq!((apps[1].id.as_str(), apps[1].name.as_str(), apps[1].is_default), ("com.b/com.b.Main", "Gallery", true));
    assert!(!apps[0].is_default);
    assert!(android::decode_apps(b"").is_empty());
    let icon = android::decode_icon(&[2, 1, 0x80ff0000_u32 as i32, 0x0000ff00]).unwrap();
    assert_eq!(icon, AppIcon::Pixels { width: 2, height: 1, rgba: vec![255, 0, 0, 128, 0, 255, 0, 0] });
    assert!(android::decode_icon(&[2, 2, 0]).is_none());
    assert_eq!(android::joined(&["a", "b"]), b"a\0b\0");
    assert_eq!(android::answer_of("ok", "x"), Ok(()));
    assert_eq!(android::answer_of("no such app", "x"), Err(OpenWithError::NoSuchApp("x".into())));
}

#[test]
fn the_default_comes_first_once() {
    let app = |id: &str, d: bool| AppInfo { id: id.into(), name: id.into(), icon: None, is_default: d };
    let out = default_first(vec![app("a", false), app("b", true), app("a", false), app("c", true)]);
    assert_eq!(out, vec![app("b", true), app("a", false), app("c", false)]);
}

/// A backend of the test's: what it was asked, its answers.
#[derive(Default)]
struct Fake {
    asked: Mutex<Vec<String>>,
}

impl OpenWithBackend for Fake {
    fn is_available(&self, feature: OpenWithFeature) -> bool {
        feature != OpenWithFeature::SetDefault
    }
    fn apps_for(&self, path: Option<&Path>, mime_type: &str) -> Result<Vec<AppInfo>, OpenWithError> {
        self.asked.lock().unwrap().push(format!("apps {} {mime_type}", path.is_some()));
        Ok(vec![AppInfo { id: "v".into(), name: "Viewer".into(), icon: None, is_default: true }])
    }
    fn open_with(&self, app_id: &str, paths: &[PathBuf], mime_types: &[String]) -> Result<(), OpenWithError> {
        self.asked.lock().unwrap().push(format!("open {app_id} {} {}", paths.len(), mime_types.join(",")));
        Ok(())
    }
    fn choose_app_for(&self, _: &Path, _: &str) -> Result<(), OpenWithError> {
        Err(OpenWithError::Cancelled)
    }
    fn set_default_app(&self, _: &str, _: &str) -> Result<(), OpenWithError> {
        Err(OpenWithError::Unsupported)
    }
}

#[test]
fn the_calls_reach_the_backend_on_a_thread_of_their_own() {
    set_open_with_backend(None);
    assert!(!is_open_with_available(OpenWithFeature::AppsFor));
    assert_eq!(block_on(apps_for_mime_type("image/png")), Err(OpenWithError::Unsupported));
    let s = Scratch::new("api");
    let png = s.write("a.png", "\u{89}PNG");
    let fake = Arc::new(Fake::default());
    set_open_with_backend(Some(fake.clone()));
    assert!(is_open_with_available(OpenWithFeature::ChooseApp));
    assert!(!is_open_with_available(OpenWithFeature::SetDefault));
    assert_eq!(block_on(apps_for(&png)).unwrap()[0].name, "Viewer");
    assert_eq!(block_on(apps_for_mime_type("Image/PNG; x=1")).unwrap().len(), 1);
    assert!(matches!(block_on(apps_for_mime_type("nothing")), Err(OpenWithError::Failed(_))));
    let missing = s.0.join("missing.txt");
    assert_eq!(block_on(apps_for(&missing)), Err(OpenWithError::NotFound(missing.clone())));
    assert_eq!(block_on(open_with("v", [&png, &png])), Ok(()));
    assert_eq!(block_on(open_with("v", [&png, &missing])), Err(OpenWithError::NotFound(missing)));
    assert_eq!(block_on(open_with("v", Vec::<PathBuf>::new())), Ok(()));
    assert_eq!(block_on(choose_app_for(&png)), Err(OpenWithError::Cancelled));
    assert_eq!(block_on(set_default_app("v", "image/png")), Err(OpenWithError::Unsupported));
    assert_eq!(
        *fake.asked.lock().unwrap(),
        ["apps true image/png", "apps false image/png", "open v 2 image/png,image/png"]
    );
    set_open_with_backend(None);
}
