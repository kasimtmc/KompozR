//! "Open terminal here" on Linux: terminals of the test's own (scripts on a PATH of the test's, each writing where it
//! started and what it was given) found as each desktop finds its own, started in a folder. The user's own
//! terminal, settings and desktop are never read: every place looked in is the test's.

#[cfg(target_os = "linux")]
mod linux {
    use kompoz_platform_sys::linux::dbus::testing::{TIMEOUT, wait_for};
    use kompoz_terminal::linux::DesktopTerminal;
    use kompoz_terminal::{TerminalBackend, TerminalError, open_terminal, set_terminal_backend};
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let dir = std::env::temp_dir().join(format!("kompoz-terminal-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            for d in ["bin", "config", "etc", "data", "work dir"] {
                std::fs::create_dir_all(dir.join(d)).unwrap();
            }
            Scratch(dir)
        }

        /// A terminal `name` on the test's PATH: it writes its working directory and arguments to `<name>.log`.
        fn terminal(&self, name: &str) {
            let script = self.0.join("bin").join(name);
            let log = self.0.join(format!("{name}.log"));
            std::fs::write(&script, format!("#!/bin/sh\n{{ pwd; for a in \"$@\"; do printf '%s\\n' \"$a\"; done; }} > '{}.part'\nmv '{0}.part' '{0}'\n", log.display()))
                .unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        fn terminals(&self, desktops: &[&str], terminal: Option<&str>) -> DesktopTerminal {
            DesktopTerminal::at(
                vec![self.0.join("bin")],
                terminal,
                desktops,
                self.0.join("config"),
                vec![self.0.join("etc")],
                vec![self.0.join("data")],
            )
        }

        /// What terminal `name` wrote: its working directory, then its arguments.
        fn ran(&self, name: &str) -> Vec<String> {
            let log = self.0.join(format!("{name}.log"));
            assert!(wait_for(TIMEOUT, || log.is_file()), "{name} didn't start");
            let lines = std::fs::read_to_string(&log).unwrap().lines().map(String::from).collect();
            std::fs::remove_file(&log).unwrap();
            lines
        }

        fn write(&self, file: &str, text: &str) {
            let path = self.0.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn name_of(t: &DesktopTerminal) -> Option<String> {
        t.terminal().map(|a| a.name)
    }

    /// KDE: kdeglobals' TerminalApplication (the user's over the system's, with its arguments), else Konsole;
    /// `$TERMINAL` before either, `xdg-terminal-exec` before all; each started in the folder, with its flag.
    pub fn kde_finds_its_terminal() {
        let s = Scratch::new("kde");
        let work = s.0.join("work dir");
        s.terminal("konsole");
        s.terminal("alacritty");
        s.terminal("kitty");
        let kde = s.terminals(&["KDE"], None);
        assert_eq!(name_of(&kde).as_deref(), Some("Konsole"));
        set_terminal_backend(Some(Arc::new(kde)));
        open_terminal(&work).unwrap();
        let w = work.to_string_lossy().into_owned();
        assert_eq!(s.ran("konsole"), [w.as_str(), "--workdir", w.as_str()]);
        s.write("etc/kdeglobals", "[General]\nTerminalApplication=kitty\n");
        s.write("config/kdeglobals", "[KDE]\nx=1\n[General]\nTerminalApplication=alacritty --class 'My Term'\n");
        let kde = s.terminals(&["KDE"], None);
        assert_eq!(name_of(&kde).as_deref(), Some("Alacritty"));
        kde.open(&work).unwrap();
        assert_eq!(s.ran("alacritty"), [w.as_str(), "--class", "My Term", "--working-directory", w.as_str()]);
        // ($TERMINAL before the desktop's, xdg-terminal-exec before all)
        let own = s.terminals(&["KDE"], Some("kitty"));
        own.open(&work).unwrap();
        assert_eq!(s.ran("kitty"), [w.as_str(), "--directory", w.as_str()]);
        s.terminal("xdg-terminal-exec");
        let xdg = s.terminals(&["KDE"], Some("kitty"));
        assert_eq!(name_of(&xdg).as_deref(), Some("Terminal"));
        xdg.open(&work).unwrap();
        assert_eq!(s.ran("xdg-terminal-exec"), [w.clone(), format!("--dir={w}")]);
        set_terminal_backend(None);
    }

    /// GNOME's settings' terminal, else the first of its own installed; COSMIC's shortcuts' action, else its
    /// terminal; Xfce's helpers.rc; none installed: no terminal.
    pub fn other_desktops_find_theirs() {
        let s = Scratch::new("others");
        let work = s.0.join("work dir");
        let w = work.to_string_lossy().into_owned();
        let none = s.terminals(&["ubuntu", "GNOME"], None);
        assert_eq!(none.terminal(), None);
        assert_eq!(none.open(&work), Err(TerminalError::NoTerminal));
        s.terminal("gnome-terminal");
        s.terminal("kgx");
        s.terminal("tilix");
        let gnome = s.terminals(&["ubuntu", "GNOME"], None);
        assert_eq!(name_of(&gnome).as_deref(), Some("Console"));
        let tilix = gnome.clone().with_settings(Arc::new(|schema, key| {
            (schema == "org.gnome.desktop.default-applications.terminal" && key == "exec").then(|| "tilix".to_string())
        }));
        tilix.open(&work).unwrap();
        assert_eq!(s.ran("tilix"), [w.clone(), format!("--working-directory={w}")]);
        // (a setting whose program isn't installed: the desktop's own)
        let gone = gnome.with_settings(Arc::new(|_, _| Some("ptyxis".to_string())));
        assert_eq!(name_of(&gone).as_deref(), Some("Console"));
        s.terminal("cosmic-term");
        s.terminal("foot");
        let cosmic = s.terminals(&["COSMIC"], None);
        assert_eq!(name_of(&cosmic).as_deref(), Some("COSMIC Terminal"));
        cosmic.open(&work).unwrap();
        assert_eq!(s.ran("cosmic-term"), [w.as_str()]);
        s.write(
            "data/cosmic/com.system76.CosmicSettings.Shortcuts/v1/system_actions",
            "{\n    Terminal: \"foot\",\n}\n",
        );
        assert_eq!(name_of(&s.terminals(&["COSMIC"], None)).as_deref(), Some("foot"));
        s.write("config/cosmic/com.system76.CosmicSettings.Shortcuts/v1/system_actions", "{ Terminal: \"tilix\" }");
        assert_eq!(name_of(&s.terminals(&["COSMIC"], None)).as_deref(), Some("Tilix"));
        s.terminal("xfce4-terminal");
        assert_eq!(name_of(&s.terminals(&["XFCE"], None)).as_deref(), Some("Xfce Terminal"));
        s.write("config/xfce4/helpers.rc", "TerminalEmulator=foot\n");
        let xfce = s.terminals(&["XFCE"], None);
        xfce.open(&work).unwrap();
        assert_eq!(s.ran("foot"), [w.clone(), format!("--working-directory={w}")]);
        // (a desktop of no default of its own: Debian's alternative)
        assert_eq!(s.terminals(&["Hyprland"], None).terminal(), None);
        s.terminal("x-terminal-emulator");
        assert_eq!(name_of(&s.terminals(&["Hyprland"], None)).as_deref(), Some("Terminal"));
        assert!(Path::new(&w).is_dir());
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    kompoz_test_runner::run(&[
        ("kde_finds_its_terminal", linux::kde_finds_its_terminal),
        ("other_desktops_find_theirs", linux::other_desktops_find_theirs),
    ]);
}
