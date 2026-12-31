//! (feature `icon-theme`) An app's named icon resolved in the desktop's icon theme, on a desktop of the test's own: a
//! process of its own (this file's one test) whose XDG directories are the test's folders (a KDE desktop whose
//! kdeglobals names the theme; no session bus: no portal asked), nothing of the user's read.

#![cfg(all(target_os = "linux", feature = "icon-theme"))]

use kompoz_open_with::AppIcon;
use std::path::PathBuf;

#[test]
fn a_named_icon_is_found_in_the_desktops_theme() {
    let dir = std::env::temp_dir().join(format!("kompoz-open-with-icons-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let write = |rel: &str, text: &str| {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    };
    write("config/kdeglobals", "[Icons]\nTheme=Mine\n");
    write(
        "data/icons/Mine/index.theme",
        "[Icon Theme]\nName=Mine\nDirectories=48x48/apps\n\n[48x48/apps]\nSize=48\nType=Fixed\n",
    );
    let icon = write("data/icons/Mine/48x48/apps/org.example.Viewer.png", "");
    // SAFETY: this test is its process's only one (an integration test file of its own): no other thread reads the
    // environment while it is set, before the library first reads it.
    unsafe {
        std::env::set_var("HOME", dir.join("home"));
        std::env::set_var("XDG_DATA_HOME", dir.join("data"));
        std::env::set_var("XDG_DATA_DIRS", dir.join("none"));
        std::env::set_var("XDG_CONFIG_HOME", dir.join("config"));
        std::env::set_var("XDG_CONFIG_DIRS", dir.join("none"));
        std::env::set_var("XDG_CURRENT_DESKTOP", "KDE");
        std::env::set_var("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent");
    }
    let named = AppIcon::Named("org.example.Viewer".into());
    assert_eq!(named.resolved(48, 1), Some(AppIcon::File(icon)));
    assert_eq!(AppIcon::Named("org.example.Missing".into()).resolved(48, 1), None);
    let file = AppIcon::File(PathBuf::from("/opt/app/icon.png"));
    assert_eq!(file.resolved(48, 1), Some(file.clone()), "a file as it is");
    let pixels = AppIcon::Pixels { width: 1, height: 1, rgba: vec![0, 0, 0, 255] };
    assert_eq!(pixels.resolved(16, 2), Some(pixels.clone()));
    let _ = std::fs::remove_dir_all(&dir);
}
