//! The Linux installs (updater.md section 6), one [`Installer`] for each kind the detection tells:
//!
//! | Kind | Install | Restart |
//! |---|---|---|
//! | AppImage ([`appimage`]) | the new file written beside `$APPIMAGE` as `.<name>.new` (`0755`, synced), renamed over it: the path kept | `$APPIMAGE` |
//! | pacman, deb, rpm ([`packages`]) | `pkexec` of the package manager on the verified file (a fixed argv) | the program, replaced in place |
//! | tar ([`tar`]) | unpacked (kompoz-archive's checks), swapped in by the library's fixed script, through `pkexec` where the prefix isn't the user's | the prefix's program |
//! | Flatpak ([`flatpak`]) | the Flatpak portal's `UpdateMonitor.Update()` from the install's remote; else its bundle opened with the software center | the portal's `Spawn` of the latest version |
//!
//! Every privileged step is `pkexec` with a fixed argv whose only variable parts are paths in the updater's own
//! folder (the user's): polkit's generic prompt; `126` is [`UpdateError::NotAuthorized`] (dismissed), `127`
//! [`UpdateError::NoPolkit`] (no authentication agent), and so is no `pkexec` at all. The programs are looked for
//! in the system's folders only (never the user's `PATH`): what runs as root is the system's.

pub(crate) mod appimage;
pub(crate) mod flatpak;
pub(crate) mod packages;
pub(crate) mod tar;

use crate::install::Installer;
use crate::kind::{Detected, InstallKind};
use crate::state::UpdateError;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The install of a Linux copy of `detected`'s kind (none for a kind that isn't Linux's, or whose parts weren't
/// found: an AppImage without `$APPIMAGE`, a tar without its prefix).
pub(crate) fn installer_for(detected: &Detected) -> Option<Rc<dyn Installer>> {
    let tools = Tools::system();
    match detected.kind {
        InstallKind::AppImage if detected.appimage.is_some() => Some(Rc::new(appimage::AppImageInstaller)),
        InstallKind::Pacman | InstallKind::Deb | InstallKind::Rpm if detected.program.is_some() => {
            Some(Rc::new(packages::PackageInstaller { tools }))
        }
        InstallKind::Tar if detected.prefix.is_some() && detected.program.is_some() => {
            Some(Rc::new(tar::TarInstaller { tools, privileged: None }))
        }
        InstallKind::Flatpak => Some(Rc::new(flatpak::FlatpakInstaller::system())),
        _ => None,
    }
}

/// The system's folders the installs' programs are looked for in (never the user's `PATH`: what runs as root is
/// the system's own).
const SYSTEM_PATH: [&str; 6] = ["/usr/local/sbin", "/usr/local/bin", "/usr/sbin", "/usr/bin", "/sbin", "/bin"];

/// Where the installs find their programs (`pkexec`, the package managers, `xdg-open`): the system's folders, or a
/// test's stubs.
#[derive(Clone, Debug)]
pub(crate) struct Tools {
    pub(crate) path: Vec<PathBuf>,
}

impl Tools {
    pub(crate) fn system() -> Tools {
        Tools { path: SYSTEM_PATH.iter().map(PathBuf::from).collect() }
    }

    /// The program `name` of the first folder that has it as an executable file.
    pub(crate) fn find(&self, name: &str) -> Option<PathBuf> {
        use std::os::unix::fs::PermissionsExt;
        self.path
            .iter()
            .map(|dir| dir.join(name))
            .find(|p| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0))
    }

    /// `argv` run as root through `pkexec` (none: [`UpdateError::NoPolkit`]); its exit status mapped: `126` not
    /// authorized, `127` no polkit agent, another failure its code and the end of what it wrote.
    pub(crate) fn pkexec(&self, argv: &[OsString]) -> Result<(), UpdateError> {
        let pkexec = self.find("pkexec").ok_or(UpdateError::NoPolkit)?;
        let (code, message) = run(&pkexec, argv)?;
        match code {
            Some(0) => Ok(()),
            Some(126) => Err(UpdateError::NotAuthorized),
            Some(127) => Err(UpdateError::NoPolkit),
            code => Err(UpdateError::InstallFailed { code, message }),
        }
    }
}

/// `program` run with `args` (no shell, no input), on this thread: its exit code (none: ended by a signal) and the
/// end of what it wrote on its error output (or its output, where that is empty).
pub(crate) fn run(program: &Path, args: &[OsString]) -> Result<(Option<i32>, String), UpdateError> {
    let out = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| UpdateError::InstallFailed { code: None, message: format!("{}: {e}", program.display()) })?;
    let text = if out.stderr.iter().all(u8::is_ascii_whitespace) { &out.stdout } else { &out.stderr };
    Ok((out.status.code(), tail(&String::from_utf8_lossy(text))))
}

/// The last lines of a program's message (what a card can show).
fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim_end).filter(|l| !l.is_empty()).collect();
    lines[lines.len().saturating_sub(4)..].join("\n")
}

/// An I/O failure of an install's step on `path`.
pub(crate) fn io_failure(path: &Path, e: std::io::Error) -> UpdateError {
    UpdateError::InstallFailed { code: None, message: format!("{}: {e}", path.display()) }
}

/// Whether the user may create files in `dir` (a probe file made and removed: the permission bits alone don't
/// say it for a read-only mount, an ACL, a root that may write anything).
pub(crate) fn writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".kompoz-updater-probe-{}", std::process::id()));
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// `path` as an argument.
pub(crate) fn arg(path: &Path) -> OsString {
    path.as_os_str().to_os_string()
}

/// `text` as an argument.
pub(crate) fn text(text: &str) -> OsString {
    OsStr::new(text).to_os_string()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::future::Future;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::Arc;
    use std::task::{Context, Poll, Wake, Waker};

    /// A folder of a test's own, removed when dropped.
    pub(crate) struct Dir(pub PathBuf);

    impl Dir {
        pub(crate) fn new(name: &str) -> Dir {
            let dir = std::env::temp_dir().join(format!("kompoz-updater-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Dir(dir)
        }

        pub(crate) fn path(&self, rel: &str) -> PathBuf {
            self.0.join(rel)
        }

        /// A file at `rel` with `text` and `mode`.
        pub(crate) fn write(&self, rel: &str, text: &str, mode: u32) -> PathBuf {
            let at = self.path(rel);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(&at, text).unwrap();
            std::fs::set_permissions(&at, std::fs::Permissions::from_mode(mode)).unwrap();
            at
        }

        /// A stub program `name` in `bin/`: records its arguments (one a line) in `<name>.argv`, then `body`.
        pub(crate) fn stub(&self, name: &str, body: &str) -> PathBuf {
            let log = self.path(&format!("{name}.argv"));
            let script =
                format!("#!/bin/sh\nfor a in \"$@\"; do printf '%s\\n' \"$a\"; done > '{}'\n{body}\n", log.display());
            self.write(&format!("bin/{name}"), &script, 0o755)
        }

        /// The arguments the stub `name` was run with.
        pub(crate) fn argv(&self, name: &str) -> Option<Vec<String>> {
            let text = std::fs::read_to_string(self.path(&format!("{name}.argv"))).ok()?;
            Some(text.lines().map(String::from).collect())
        }

        pub(crate) fn tools(&self) -> Tools {
            Tools { path: vec![self.path("bin")] }
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            make_writable(&self.0);
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Every folder under `dir` made writable again (a test's read-only ones), so it can be removed.
    pub(crate) fn make_writable(dir: &Path) {
        if std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()) {
            let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755));
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                make_writable(&entry.path());
            }
        }
    }

    /// Whether the tests run as root (who may write a read-only folder: the permission tests are skipped then).
    pub(crate) fn root() -> bool {
        let probe = Dir::new("root-probe");
        let ro = probe.path("ro");
        std::fs::create_dir(&ro).unwrap();
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
        writable(&ro)
    }

    /// An install of Raf 0.2.0 (the Cargo package `raf`) over 0.1.0 for `detected`, its file `file`, staged in
    /// `staging`, started with `--open "a b"`.
    pub(crate) fn job(detected: Detected, file: Option<PathBuf>, staging: PathBuf) -> crate::install::InstallJob {
        use crate::state::{AppUpdateInfo, UpdateAvailability};
        crate::install::InstallJob {
            file,
            info: AppUpdateInfo {
                update_availability: UpdateAvailability::UpdateAvailable,
                available_version: "0.2.0".into(),
                tag: "v0.2.0".into(),
                prerelease: false,
                published_at: String::new(),
                release_notes: String::new(),
                release_page: "https://github.com/kasimtmc/Raf/releases/tag/v0.2.0".into(),
                assets: Vec::new(),
                install_assets: Vec::new(),
                total_bytes_to_download: 0,
            },
            detected,
            config: crate::AppUpdateConfig {
                repository: "kasimtmc/Raf".into(),
                current_version: "0.1.0".into(),
                package: "raf".into(),
                app_name: "Raf".into(),
                ..Default::default()
            },
            staging,
            args: vec!["--open".into(), "a b".into()],
        }
    }

    /// An install's events, the states told kept.
    pub(crate) fn events() -> (crate::install::InstallEvents, Rc<std::cell::RefCell<Vec<crate::AppUpdateState>>>) {
        let told: Rc<std::cell::RefCell<Vec<crate::AppUpdateState>>> = Rc::default();
        let keep = told.clone();
        (crate::install::InstallEvents { set: Rc::new(move |s| keep.borrow_mut().push(s)) }, told)
    }

    struct Thread(std::thread::Thread);

    impl Wake for Thread {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    /// `future` run to its end on this thread (an install's future: its steps on the coroutines' workers).
    pub(crate) fn block_on<T>(future: impl Future<Output = T>) -> T {
        let waker = Waker::from(Arc::new(Thread(std::thread::current())));
        let mut cx = Context::from_waker(&waker);
        let mut future = std::pin::pin!(future);
        loop {
            if let Poll::Ready(v) = future.as_mut().poll(&mut cx) {
                return v;
            }
            std::thread::park_timeout(std::time::Duration::from_millis(50));
        }
    }

    #[test]
    fn pkexecs_exit_statuses() {
        let dir = Dir::new("pkexec-codes");
        let tools = dir.tools();
        let argv = [text("/usr/bin/true"), text("a b")];
        assert_eq!(tools.pkexec(&argv), Err(UpdateError::NoPolkit), "no pkexec");
        for (code, expected) in [
            (0, Ok(())),
            (126, Err(UpdateError::NotAuthorized)),
            (127, Err(UpdateError::NoPolkit)),
            (3, Err(UpdateError::InstallFailed { code: Some(3), message: "it broke".into() })),
        ] {
            dir.stub("pkexec", &format!("echo 'it broke' >&2; exit {code}"));
            assert_eq!(tools.pkexec(&argv), expected, "{code}");
            assert_eq!(dir.argv("pkexec").unwrap(), ["/usr/bin/true", "a b"]);
        }
        // (a file that isn't executable isn't a program)
        dir.write("bin/pkexec", "#!/bin/sh\nexit 0\n", 0o644);
        assert_eq!(tools.pkexec(&argv), Err(UpdateError::NoPolkit));
    }

    #[test]
    fn the_programs_are_the_systems() {
        assert!(Tools::system().path.iter().all(|p| p.is_absolute() && !p.starts_with("/home")));
        assert!(Tools::system().find("sh").is_some_and(|p| p.is_absolute()));
        assert!(Tools::system().find("kompoz-no-such-program").is_none());
        assert_eq!(tail("a\n\nb\nc\nd\ne\n"), "b\nc\nd\ne");
    }

    #[test]
    fn each_linux_kind_has_its_install() {
        let mut d = Detected::of(InstallKind::AppImage);
        assert!(installer_for(&d).is_none(), "no $APPIMAGE");
        d.appimage = Some("/x/Raf.AppImage".into());
        assert!(installer_for(&d).is_some());
        for kind in [InstallKind::Pacman, InstallKind::Deb, InstallKind::Rpm] {
            let mut d = Detected::of(kind);
            assert!(installer_for(&d).is_none(), "no program");
            d.program = Some("/usr/lib/raf/raf".into());
            assert!(installer_for(&d).is_some());
        }
        let mut d = Detected::of(InstallKind::Tar);
        d.program = Some("/home/u/.local/lib/raf/raf".into());
        assert!(installer_for(&d).is_none(), "no prefix");
        d.prefix = Some("/home/u/.local".into());
        assert!(installer_for(&d).is_some());
        assert!(installer_for(&Detected::of(InstallKind::Flatpak)).is_some());
        for kind in [InstallKind::None, InstallKind::Android, InstallKind::Store("x".into()), InstallKind::WindowsZip] {
            assert!(installer_for(&Detected::of(kind)).is_none());
        }
        // (the manager's seam names them)
        assert!(crate::install::installer_for(&Detected::of(InstallKind::Flatpak)).is_some());
    }
}
