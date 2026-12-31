//! "Set as wallpaper" on Linux, each desktop's way on what the test sets up of its own: the desktop portal and Plasma's
//! shell played by the test on a D-Bus of its own; GSettings (its keyfile backend in a configuration folder of the
//! test's, never the user's dconf) and KDE's kwriteconfig6 (the same folder) run for real where they are installed;
//! COSMIC's configuration files in that folder. The user's wallpaper and settings are never touched.
//!
//! Without dbus-daemon the D-Bus parts are skipped, unless `KOMPOZ_DBUS_REQUIRED=1` (CI) makes that a failure.

#[cfg(target_os = "linux")]
mod linux {
    use kompoz_platform_sys::linux::dbus::testing::{TIMEOUT, TestBus};
    use kompoz_platform_sys::linux::dbus::{Message, MessageType, Value};
    use kompoz_wallpaper::linux::{
        COSMIC_BACKGROUND, DesktopWallpaper, PLASMA_SHELL, PLASMA_SHELL_INTERFACE, PORTAL, REQUEST, WALLPAPER,
        WallpaperDesktop,
    };
    use kompoz_wallpaper::{WallpaperBackend, WallpaperError, WallpaperTarget, file_uri};
    use std::io::Read;
    use std::path::{Path, PathBuf};
    use std::sync::mpsc;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let dir = std::env::temp_dir().join(format!("kompoz-wallpaper-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("config")).unwrap();
            std::fs::write(dir.join("my dunes.png"), b"\x89PNG\r\n\x1a\nthe picture").unwrap();
            Scratch(dir)
        }
        fn picture(&self) -> PathBuf {
            self.0.join("my dunes.png")
        }
        fn config(&self) -> PathBuf {
            self.0.join("config")
        }
        /// The backend of `desktop`, its programs the system's, run in the test's configuration folder only.
        fn backend(&self, desktop: WallpaperDesktop, bus: &str) -> DesktopWallpaper {
            let config = self.config().to_string_lossy().into_owned();
            let env = vec![
                ("XDG_CONFIG_HOME".to_string(), config),
                // (GSettings' keyfile in that folder, never the user's dconf)
                ("GSETTINGS_BACKEND".to_string(), "keyfile".to_string()),
                ("DBUS_SESSION_BUS_ADDRESS".to_string(), bus.to_string()),
            ];
            let path = std::env::var("PATH").unwrap_or_default();
            DesktopWallpaper::at(desktop, bus, self.config(), std::env::split_paths(&path).collect(), env)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn installed(program: &str) -> bool {
        std::env::var("PATH").is_ok_and(|p| std::env::split_paths(&p).any(|d| d.join(program).is_file()))
    }

    /// The portal's SetWallpaperFile: the picture's bytes passed as a descriptor, `set-on` each target's, no preview;
    /// the user's "no" is Cancelled.
    pub fn the_portal_sets_it() {
        let Some(bus) = TestBus::start() else { return };
        let s = Scratch::new("portal");
        let mut portal = bus.connect();
        portal.request_name(PORTAL, 0).unwrap();
        let (heard, hear) = mpsc::channel();
        std::thread::spawn(move || {
            let mut answer = 0u32;
            while let Ok(Some(m)) = portal.read(Some(std::time::Duration::from_secs(30)), None) {
                if m.kind != MessageType::MethodCall || m.interface.as_deref() != Some(WALLPAPER) {
                    continue;
                }
                assert_eq!((m.member.as_deref(), m.signature().as_str()), (Some("SetWallpaperFile"), "sha{sv}"));
                let mut fd = std::fs::File::from(portal.take_fds(&m).remove(0));
                let mut bytes = Vec::new();
                fd.read_to_end(&mut bytes).unwrap();
                let options = m.arg(2).unwrap();
                let get = |k: &str| options.get(k).map(|v| v.unwrap_variants().clone());
                let token = get("handle_token").unwrap().as_str().unwrap().to_string();
                let sender = m.sender.clone().unwrap().trim_start_matches(':').replace('.', "_");
                let path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
                portal.reply(&m, vec![Value::path(&path)]).unwrap();
                let response = Message::signal(&path, REQUEST, "Response")
                    .with_body(vec![Value::Uint32(answer), Value::empty_properties()]);
                portal.send(&response).unwrap();
                heard.send((bytes, get("set-on").unwrap().as_str().unwrap().to_string(), get("show-preview"))).unwrap();
                answer = 1;
            }
        });
        let backend = s.backend(WallpaperDesktop::Portal, &bus.address);
        for t in [WallpaperTarget::Desktop, WallpaperTarget::LockScreen, WallpaperTarget::Both] {
            assert!(backend.supports(t));
        }
        backend.set(&s.picture(), WallpaperTarget::Both).unwrap();
        let (bytes, set_on, preview) = hear.recv_timeout(TIMEOUT).unwrap();
        assert_eq!((bytes.as_slice(), set_on.as_str()), (&b"\x89PNG\r\n\x1a\nthe picture"[..], "both"));
        assert_eq!(preview, Some(Value::Boolean(false)));
        assert_eq!(backend.set(&s.picture(), WallpaperTarget::LockScreen), Err(WallpaperError::Cancelled));
        assert_eq!(hear.recv_timeout(TIMEOUT).unwrap().1, "lockscreen");
    }

    /// Plasma: every desktop's picture through its shell's script, the lock screen's in kscreenlockerrc
    /// (kwriteconfig6, run in the test's folder where it is installed).
    pub fn plasma_sets_desktops_and_the_lock_screen() {
        let Some(bus) = TestBus::start() else { return };
        let s = Scratch::new("plasma");
        let mut shell = bus.connect();
        shell.request_name(PLASMA_SHELL, 0).unwrap();
        let (heard, hear) = mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(Some(m)) = shell.read(Some(std::time::Duration::from_secs(30)), None) {
                if m.kind == MessageType::MethodCall && m.interface.as_deref() == Some(PLASMA_SHELL_INTERFACE) {
                    assert_eq!(
                        (m.path.as_deref(), m.member.as_deref()),
                        (Some("/PlasmaShell"), Some("evaluateScript"))
                    );
                    shell.reply(&m, Vec::new()).unwrap();
                    heard.send(m.arg(0).and_then(Value::as_str).unwrap().to_string()).unwrap();
                }
            }
        });
        let backend = s.backend(WallpaperDesktop::Plasma, &bus.address);
        assert!(backend.supports(WallpaperTarget::LockScreen));
        let uri = file_uri(&s.picture());
        assert!(uri.ends_with("/my%20dunes.png"), "{uri}");
        backend.set(&s.picture(), WallpaperTarget::Desktop).unwrap();
        let script = hear.recv_timeout(TIMEOUT).unwrap();
        assert!(script.contains("desktops()") && script.contains(&format!("d.writeConfig(\"Image\", \"{uri}\")")));
        assert!(!s.config().join("kscreenlockerrc").exists(), "the desktop alone");
        if !installed("kwriteconfig6") && !installed("kwriteconfig5") {
            println!("  (no kwriteconfig6: the lock screen's part skipped)");
            return;
        }
        backend.set(&s.picture(), WallpaperTarget::LockScreen).unwrap();
        assert!(hear.try_recv().is_err(), "the lock screen alone");
        let rc = std::fs::read_to_string(s.config().join("kscreenlockerrc")).unwrap();
        assert!(rc.contains("[Greeter]\nWallpaperPlugin=org.kde.image"), "{rc}");
        assert!(
            rc.contains(&format!("[Greeter][Wallpaper][org.kde.image][General]\nImage={uri}\nPreviewImage={uri}")),
            "{rc}"
        );
    }

    /// GNOME: picture-uri and picture-uri-dark (and the screensaver's for both), through gsettings writing the test's
    /// keyfile; MATE's and Cinnamon's where their schemas are installed, an error where not; the lock screen alone
    /// unsupported.
    pub fn gsettings_desktops_set_it() {
        if !installed("gsettings") {
            println!("  (no gsettings: skipped)");
            return;
        }
        let s = Scratch::new("gnome");
        let gnome = s.backend(WallpaperDesktop::Gnome, "unix:path=/nonexistent");
        assert!(!gnome.supports(WallpaperTarget::LockScreen) && gnome.supports(WallpaperTarget::Both));
        assert_eq!(gnome.set(&s.picture(), WallpaperTarget::LockScreen), Err(WallpaperError::Unsupported));
        let schemas = std::process::Command::new("gsettings").arg("list-schemas").output().unwrap();
        let schemas = String::from_utf8_lossy(&schemas.stdout).into_owned();
        let has = |schema: &str| schemas.lines().any(|l| l == schema);
        let keyfile = || std::fs::read_to_string(s.config().join("glib-2.0/settings/keyfile")).unwrap_or_default();
        let uri = file_uri(&s.picture());
        if has("org.gnome.desktop.background") {
            gnome.set(&s.picture(), WallpaperTarget::Both).unwrap();
            let k = keyfile();
            assert!(k.contains(&format!("[org/gnome/desktop/background]\npicture-uri='{uri}'")), "{k}");
            assert!(k.contains(&format!("picture-uri-dark='{uri}'")), "{k}");
            if has("org.gnome.desktop.screensaver") {
                assert!(k.contains(&format!("[org/gnome/desktop/screensaver]\npicture-uri='{uri}'")), "{k}");
            }
        } else {
            assert!(matches!(gnome.set(&s.picture(), WallpaperTarget::Desktop), Err(WallpaperError::Failed(_))));
        }
        let mate =
            s.backend(WallpaperDesktop::Mate, "unix:path=/nonexistent").set(&s.picture(), WallpaperTarget::Desktop);
        if has("org.mate.background") {
            mate.unwrap();
            assert!(keyfile().contains(&format!("picture-filename='{}'", s.picture().display())));
        } else {
            assert!(matches!(mate, Err(WallpaperError::Failed(why)) if why.contains("gsettings")));
        }
        let cinnamon =
            s.backend(WallpaperDesktop::Cinnamon, "unix:path=/nonexistent").set(&s.picture(), WallpaperTarget::Both);
        assert_eq!(cinnamon.is_ok(), has("org.cinnamon.desktop.background"));
    }

    /// COSMIC: the entry for every display written (a new one cosmic-bg's defaults, an old one's other fields kept),
    /// the same on every display.
    pub fn cosmic_writes_its_configuration() {
        let s = Scratch::new("cosmic");
        let cosmic = s.backend(WallpaperDesktop::Cosmic, "unix:path=/nonexistent");
        cosmic.set(&s.picture(), WallpaperTarget::Desktop).unwrap();
        let dir = s.config().join(COSMIC_BACKGROUND);
        let all = std::fs::read_to_string(dir.join("all")).unwrap();
        assert!(all.contains(&format!("source: Path(\"{}\"),", s.picture().display())), "{all}");
        assert_eq!(std::fs::read_to_string(dir.join("same-on-all")).unwrap(), "true");
        std::fs::write(
            dir.join("all"),
            "(\n    output: \"all\",\n    source: Color(Single((0.0, 0.0, 0.0))),\n    scaling_mode: Stretch,\n)",
        )
        .unwrap();
        let other = s.0.join("other.jpg");
        std::fs::write(&other, b"\xff\xd8\xff").unwrap();
        cosmic.set(&other, WallpaperTarget::Both).unwrap();
        let all = std::fs::read_to_string(dir.join("all")).unwrap();
        assert!(
            all.contains(&format!("    source: Path(\"{}\"),\n    scaling_mode: Stretch,", other.display())),
            "{all}"
        );
        assert!(!dir.join("all.kompoz-part").exists());
        assert!(Path::new(&dir).is_dir());
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    kompoz_test_runner::run(&[
        ("the_portal_sets_it", linux::the_portal_sets_it),
        ("plasma_sets_desktops_and_the_lock_screen", linux::plasma_sets_desktops_and_the_lock_screen),
        ("gsettings_desktops_set_it", linux::gsettings_desktops_set_it),
        ("cosmic_writes_its_configuration", linux::cosmic_writes_its_configuration),
    ]);
}
