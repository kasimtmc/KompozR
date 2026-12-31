//! Icon themes on Linux against folders of the test's own (base directories with themes that inherit each other,
//! hicolor, unthemed icons; the desktop's settings files) and a dbus-daemon of its own where the test plays the
//! desktop portal's settings: nothing of the desktop's read. Without dbus-daemon the portal's part is skipped, unless
//! `KOMPOZ_DBUS_REQUIRED=1` (CI) makes that a failure.

#![cfg(target_os = "linux")]

use kompoz_icon_theme::current::{gtk_theme, kde_theme, portal_theme};
use kompoz_icon_theme::freedesktop::{IconThemes, MimeIcons};
use kompoz_icon_theme::{IconThemeFeature, is_icon_theme_available};
use kompoz_platform_sys::linux::dbus::testing::TestBus;
use kompoz_platform_sys::linux::dbus::{MessageType, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "kompoz-icon-theme-it-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.0.join(rel)
    }

    fn write(&self, rel: &str, text: &str) -> PathBuf {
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

/// Two base directories: the user's (`user/`, a theme of its own and an icon added to the system's Parent) and the
/// system's (`system/`: Child inheriting Parent, Parent, hicolor), with unthemed icons in `pixmaps/`.
fn themes(s: &Scratch) -> IconThemes {
    s.write(
        "system/Child/index.theme",
        "[Icon Theme]\nName=Child\nName[tr]=Çocuk\nComment=A theme\nInherits=Parent\nExample=folder\n\
         Directories=16x16/apps,48x48/apps,scalable/apps\nScaledDirectories=24x24@2/apps\n\n\
         [16x16/apps]\nSize=16\nType=Fixed\n\n[48x48/apps]\nSize=48\nType=Threshold\nThreshold=4\n\n\
         [24x24@2/apps]\nSize=24\nScale=2\nType=Fixed\n\n\
         [scalable/apps]\nSize=64\nMinSize=32\nMaxSize=256\nType=Scalable\n",
    );
    s.write("system/Child/16x16/apps/viewer.png", "");
    s.write("system/Child/48x48/apps/viewer.png", "");
    s.write("system/Child/scalable/apps/viewer.svg", "");
    s.write("system/Child/24x24@2/apps/viewer.png", "");
    s.write("system/Child/48x48/apps/both.xpm", "");
    s.write("system/Child/48x48/apps/both.png", "");
    s.write(
        "system/Parent/index.theme",
        "[Icon Theme]\nName=Parent\nInherits=Child\nDirectories=32x32/places\n\n[32x32/places]\nSize=32\nType=Fixed\n",
    );
    s.write("system/Parent/32x32/places/folder.png", "");
    s.write("user/Parent/32x32/places/folder-music.png", "");
    s.write(
        "system/hicolor/index.theme",
        "[Icon Theme]\nName=Hicolor\nHidden=true\nDirectories=48x48/apps\n\n[48x48/apps]\nSize=48\nType=Fixed\n",
    );
    s.write("system/hicolor/48x48/apps/org.example.Only.png", "");
    s.write("pixmaps/unthemed.xpm", "");
    std::fs::create_dir_all(s.path("user")).unwrap();
    IconThemes::at(vec![s.path("user"), s.path("system")], vec![s.path("pixmaps")])
}

fn rel(s: &Scratch, p: Option<PathBuf>) -> Option<String> {
    p.map(|p| p.strip_prefix(&s.0).unwrap().to_string_lossy().into_owned())
}

#[test]
fn icons_are_looked_up_as_the_specification_says() {
    let s = Scratch::new("lookup");
    let t = themes(&s);
    let find = |names: &[&str], size, scale| rel(&s, t.lookup("Child", names, size, scale));
    // A directory whose size matches: a fixed one exactly, a threshold one within its threshold, a scalable one
    // in its range; png before xpm.
    assert_eq!(find(&["viewer"], 16, 1).as_deref(), Some("system/Child/16x16/apps/viewer.png"));
    assert_eq!(find(&["viewer"], 50, 1).as_deref(), Some("system/Child/48x48/apps/viewer.png"));
    assert_eq!(find(&["viewer"], 200, 1).as_deref(), Some("system/Child/scalable/apps/viewer.svg"));
    assert_eq!(find(&["both"], 48, 1).as_deref(), Some("system/Child/48x48/apps/both.png"));
    // A scale of its own; else the closest in pixels (24 at 3 is 72: the scalable range is nearer than 48 + 4).
    assert_eq!(find(&["viewer"], 24, 2).as_deref(), Some("system/Child/24x24@2/apps/viewer.png"));
    assert_eq!(find(&["viewer"], 20, 1).as_deref(), Some("system/Child/16x16/apps/viewer.png"), "closest: 16");
    assert_eq!(find(&["viewer"], 300, 1).as_deref(), Some("system/Child/scalable/apps/viewer.svg"));
    // The parent theme (its directories in every base directory: the user's added icon), each theme once though
    // they inherit each other; then hicolor; then the unthemed icons.
    assert_eq!(find(&["folder"], 32, 1).as_deref(), Some("system/Parent/32x32/places/folder.png"));
    assert_eq!(find(&["folder-music"], 32, 1).as_deref(), Some("user/Parent/32x32/places/folder-music.png"));
    assert_eq!(find(&["org.example.Only"], 16, 1).as_deref(), Some("system/hicolor/48x48/apps/org.example.Only.png"));
    assert_eq!(find(&["unthemed"], 16, 1).as_deref(), Some("pixmaps/unthemed.xpm"));
    assert_eq!(find(&["nothing"], 16, 1), None);
    // Several names: each in a theme before the next theme (the second name found in Child, its scalable one,
    // beats the first in Parent); a name with a slash is never a file's.
    assert_eq!(find(&["folder", "viewer"], 32, 1).as_deref(), Some("system/Child/scalable/apps/viewer.svg"));
    assert_eq!(find(&["nothing", "folder"], 32, 1).as_deref(), Some("system/Parent/32x32/places/folder.png"));
    assert_eq!(find(&["../Child/16x16/apps/viewer"], 16, 1), None);
    // A theme that isn't installed: hicolor's alone.
    assert_eq!(
        rel(&s, t.lookup("Missing", &["org.example.Only"], 48, 1)).as_deref(),
        Some("system/hicolor/48x48/apps/org.example.Only.png")
    );
    assert_eq!(t.lookup("Missing", &["viewer"], 48, 1), None);
}

#[test]
fn what_is_read_is_kept_until_a_directory_changes_or_a_reload() {
    let s = Scratch::new("kept");
    let t = themes(&s);
    assert_eq!(t.lookup("Child", &["late"], 48, 1), None);
    s.write("system/Child/48x48/apps/late.png", "");
    // (the answer is kept: the directory is looked at again only after a while)
    t.reload();
    assert_eq!(rel(&s, t.lookup("Child", &["late"], 48, 1)).as_deref(), Some("system/Child/48x48/apps/late.png"));
    // A file gone is looked for again.
    std::fs::remove_file(s.path("system/Child/48x48/apps/late.png")).unwrap();
    std::thread::sleep(Duration::from_millis(10));
    t.reload();
    assert_eq!(t.lookup("Child", &["late"], 48, 1), None);
}

#[test]
fn themes_installed_and_their_names() {
    let s = Scratch::new("installed");
    let t = themes(&s);
    // (by their names in the user's language: Child is Çocuk in Turkish)
    let mut ids: Vec<String> = t.installed().into_iter().map(|t| t.id).collect();
    ids.sort();
    assert_eq!(ids, ["Child", "Parent"], "hicolor is hidden");
    let child = t.theme("Child").unwrap();
    assert_eq!((child.comment.as_deref(), child.example.as_deref()), (Some("A theme"), Some("folder")));
    assert_eq!(child.inherits, ["Parent"]);
    assert!(t.theme("Missing").is_none());
}

#[test]
fn a_types_icon_names() {
    let s = Scratch::new("mime");
    s.write("high/mime/icons", "application/x-thing:thing-icon\n");
    s.write("low/mime/icons", "application/x-thing:ignored\n");
    s.write("low/mime/generic-icons", "application/x-thing:package-x-generic\ntext/plain:text-x-generic\n");
    let icons = MimeIcons::at(&[s.path("high/mime"), s.path("low/mime")]);
    assert_eq!(
        icons.names("application/x-thing", &[]),
        ["thing-icon", "application-x-thing", "package-x-generic", "application-x-generic"]
    );
}

#[test]
fn the_desktops_theme_from_its_files() {
    let s = Scratch::new("settings");
    s.write("user/kdeglobals", "[General]\nName=x\n[Icons]\nTheme=breeze-dark\n");
    s.write("system/kdeglobals", "[Icons]\nTheme=oxygen\n");
    s.write("system/gtk-3.0/settings.ini", "[Settings]\ngtk-icon-theme-name=Papirus\n");
    let dirs = [s.path("user"), s.path("system")];
    assert_eq!(kde_theme(&dirs).as_deref(), Some("breeze-dark"));
    assert_eq!(kde_theme(&dirs[1..]).as_deref(), Some("oxygen"));
    assert_eq!(gtk_theme(&dirs).as_deref(), Some("Papirus"));
    s.write("user/gtk-4.0/settings.ini", "[Settings]\ngtk-icon-theme-name=Adwaita\n");
    assert_eq!(gtk_theme(&dirs).as_deref(), Some("Adwaita"), "gtk-4.0's first");
    assert_eq!(kde_theme(&[s.path("none")]), None);
}

#[test]
fn gnomes_theme_through_the_settings_portal() {
    let Some(bus) = TestBus::start() else { return };
    let mut b = bus.connect();
    assert_eq!(b.request_name("org.freedesktop.portal.Desktop", 4).unwrap(), 1);
    let address = bus.address.clone();
    let asked = std::thread::spawn(move || portal_theme(&address));
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let mut members = Vec::new();
    while std::time::Instant::now() < deadline && members.len() < 2 {
        let Some(m) = b.read(Some(Duration::from_millis(20)), None).unwrap() else { continue };
        if m.kind != MessageType::MethodCall || b.answer_peer(&m).unwrap() {
            continue;
        }
        let member = m.member.clone().unwrap();
        assert_eq!(m.body, [Value::str("org.gnome.desktop.interface"), Value::str("icon-theme")]);
        if member == "ReadOne" {
            // (an older portal: no ReadOne; its Read answers a variant of a variant)
            b.reply_error(&m, "org.freedesktop.DBus.Error.UnknownMethod", "no ReadOne").unwrap();
        } else {
            b.reply(&m, vec![Value::Variant(Box::new(Value::Variant(Box::new(Value::str("Yaru")))))]).unwrap();
        }
        members.push(member);
    }
    assert_eq!(asked.join().unwrap().as_deref(), Some("Yaru"));
    assert_eq!(members, ["ReadOne", "Read"]);
}

#[test]
fn linux_has_both() {
    assert!(is_icon_theme_available(IconThemeFeature::NamedIcons));
    assert!(is_icon_theme_available(IconThemeFeature::FileTypeIcons));
}

/// The system's own themes (read only), where it has Adwaita or breeze: a folder's icon found in them.
#[test]
fn the_systems_themes() {
    let system = PathBuf::from("/usr/share/icons");
    let t = IconThemes::at(vec![system.clone()], vec![]);
    let Some(theme) = ["Adwaita", "breeze"].into_iter().find(|id| t.theme(id).is_some()) else {
        println!("  (no Adwaita or breeze: skipped)");
        return;
    };
    let found = t.lookup(theme, &["folder"], 32, 1).expect("a folder icon");
    assert!(found.starts_with(&system) && found.is_file(), "{}", found.display());
}
