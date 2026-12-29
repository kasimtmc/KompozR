//! The Windows zip's install (`windows-zip`): the packager's `<pkg>-<v>-windows-<arch>.zip` swapped into the
//! program's folder ([`apply`]: unpacked into `<dir>\.update\`, the running `.exe` and every file it replaces
//! renamed `.old`, the new ones moved in, each step undone where one fails), then `RestartRequired`: `restart()`
//! starts the new `.exe` with the old process's id to wait for. A folder that needs elevation (`Program Files`):
//! the same step re-run elevated through UAC (`elevate.rs`), the program itself with `--kompoz-update-apply`, run by
//! the library's register hook before any window ([`run_from_arguments`]). What an update renamed aside is removed
//! at the next start.
//!
//! A packaged copy (an MSIX: `store:msix`) has no install here: its updates are the system's (the Store, or App
//! Installer for a sideloaded package), as the detection says.

pub(crate) mod apply;
#[cfg(windows)]
mod elevate;

use crate::install::{InstallEvents, InstallJob, Installed, Installer};
use crate::kind::Detected;
use crate::restart::Restart;
use crate::state::UpdateError;
use apply::{Apply, ApplyError};
use kompoz_http::LocalBoxFuture;
use std::path::Path;
use std::sync::Arc;

/// The elevated step: what runs [`Apply`] where this process can't write the folder.
pub(crate) type Elevate = Arc<dyn Fn(&Apply) -> Result<(), UpdateError> + Send + Sync>;

/// The Windows zip's install.
pub(crate) struct WindowsZip {
    elevate: Elevate,
}

impl WindowsZip {
    /// The system's: UAC for the elevated step.
    #[cfg(windows)]
    pub(crate) fn system() -> WindowsZip {
        WindowsZip { elevate: Arc::new(elevate::run) }
    }

    /// One whose elevated step is `elevate` (a test's).
    #[cfg(test)]
    pub(crate) fn with(elevate: Elevate) -> WindowsZip {
        WindowsZip { elevate }
    }
}

/// The swap of `step`: here where the folder can be written, else by the elevated step.
fn swap(step: &Apply, elevate: &Elevate) -> Result<(), UpdateError> {
    match apply::apply(step) {
        Ok(()) => Ok(()),
        Err(ApplyError::NotWritable(_)) => elevate(step),
        Err(ApplyError::Mismatch) => Err(UpdateError::ChecksumMismatch {
            file: step.zip.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        }),
        Err(ApplyError::Failed(message)) => Err(UpdateError::InstallFailed { code: None, message }),
    }
}

impl Installer for WindowsZip {
    fn install(
        &self,
        job: InstallJob,
        _events: InstallEvents,
    ) -> LocalBoxFuture<'static, Result<Installed, UpdateError>> {
        let elevate = self.elevate.clone();
        Box::pin(async move {
            let missing = |what: &str| UpdateError::InstallFailed { code: None, message: format!("no {what}") };
            let zip = job.file.ok_or_else(|| missing("downloaded zip"))?;
            let sha256 = job.sha256.ok_or_else(|| missing("digest of the zip"))?;
            let program = job.detected.program.ok_or_else(|| missing("program's path"))?;
            let (Some(dir), Some(name)) = (program.parent(), program.file_name()) else {
                return Err(missing("program's folder"));
            };
            let step = Apply { zip, sha256, dir: dir.to_path_buf(), program: name.to_os_string() };
            let new_program = apply::plain_path(&step.dir).join(&step.program);
            kompoz_coroutines::with_background(move || swap(&step, &elevate)).await?;
            Ok(Installed::Restart(Restart::Program { program: new_program, args: job.args }))
        })
    }

    fn clean_up(&self, detected: &Detected) {
        let Some(dir) = detected.program.as_deref().and_then(Path::parent).map(Path::to_path_buf) else { return };
        kompoz_coroutines::run_in_background(move || {
            apply::clean(&dir);
        });
    }
}

/// The library's register hook's part: started as the elevated step (`--kompoz-update-apply …`), the swap done
/// and the process ended with its code, before anything else of the app runs.
#[cfg(windows)]
pub(crate) fn run_from_arguments() {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if !apply::asks_for_step(&args) {
        return;
    }
    let code = match std::env::current_exe() {
        Ok(program) => apply::elevated_step(&args, &program),
        Err(_) => apply::code::USAGE,
    };
    std::process::exit(code as i32);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::apply::tests::{Folder, NEW, old_version, zip_of};
    use super::*;
    use crate::config::AppUpdateConfig;
    use crate::install::installer_for;
    use crate::kind::InstallKind;
    use crate::state::{AppUpdateInfo, UpdateAvailability};
    use std::future::Future;
    use std::rc::Rc;
    use std::sync::Mutex;
    use std::task::{Context, Poll, Wake, Waker};

    /// `future` run on this thread to its end (its work on the coroutines' workers).
    pub(crate) fn block_on<T>(future: impl Future<Output = T>) -> T {
        struct Unpark(std::thread::Thread);
        impl Wake for Unpark {
            fn wake(self: Arc<Self>) {
                self.0.unpark();
            }
        }
        let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
        let mut cx = Context::from_waker(&waker);
        let mut future = std::pin::pin!(future);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        loop {
            if let Poll::Ready(value) = future.as_mut().poll(&mut cx) {
                return value;
            }
            assert!(std::time::Instant::now() < deadline, "the install never ended");
            std::thread::park_timeout(std::time::Duration::from_millis(50));
        }
    }

    pub(crate) fn info() -> AppUpdateInfo {
        AppUpdateInfo {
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
        }
    }

    pub(crate) fn events() -> InstallEvents {
        InstallEvents { set: Rc::new(|_| {}) }
    }

    fn job(f: &Folder, sha256: [u8; 32]) -> InstallJob {
        InstallJob {
            file: Some(f.0.join("raf.zip")),
            sha256: Some(sha256),
            info: info(),
            detected: Detected { program: Some(f.0.join("app/raf.exe")), ..Detected::of(InstallKind::WindowsZip) },
            config: AppUpdateConfig::default(),
            staging: f.0.join("updates"),
            args: vec!["--open".into(), "a file.txt".into()],
        }
    }

    #[test]
    fn the_install_swaps_and_ends_in_a_restart_of_the_new_exe() {
        let f = Folder::new("install");
        old_version(&f);
        let sha = zip_of(&f.0.join("raf.zip"), &NEW);
        let elevated = Arc::new(Mutex::new(0));
        let counted = elevated.clone();
        let installer = WindowsZip::with(Arc::new(move |_| {
            *counted.lock().unwrap() += 1;
            Ok(())
        }));
        let Installed::Restart(Restart::Program { program, args }) =
            block_on(installer.install(job(&f, sha), events())).unwrap()
        else {
            panic!("not a restart of the program")
        };
        assert_eq!(program, f.0.join("app/raf.exe"));
        assert_eq!(args, vec![std::ffi::OsString::from("--open"), "a file.txt".into()]);
        assert_eq!(f.read("app/raf.exe").as_deref(), Some("new exe"));
        assert_eq!(*elevated.lock().unwrap(), 0, "a folder it writes needs no elevation");

        // The next start's clean-up, on a worker.
        installer.clean_up(&job(&f, sha).detected);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while f.0.join("app/raf.exe.old").exists() {
            assert!(std::time::Instant::now() < deadline, "never cleaned");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        // A wrong digest: ChecksumMismatch, the folder unchanged.
        let mut bad = zip_of(&f.0.join("raf.zip"), &[("raf.exe", "newer")]);
        bad[0] ^= 1;
        let e = block_on(installer.install(job(&f, bad), events())).err().unwrap();
        assert_eq!(e, UpdateError::ChecksumMismatch { file: "raf.zip".into() });
        assert_eq!(f.read("app/raf.exe").as_deref(), Some("new exe"));
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_it_cant_write_goes_through_the_elevated_step_and_uacs_no_is_not_authorized() {
        use std::os::unix::fs::PermissionsExt;
        let f = Folder::new("install-elevated");
        old_version(&f);
        let sha = zip_of(&f.0.join("raf.zip"), &NEW);
        let app = f.0.join("app");
        std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o555)).unwrap();
        if std::fs::write(app.join("probe"), "").is_ok() {
            return;
        }
        // UAC declined.
        let declined = WindowsZip::with(Arc::new(|_| Err(UpdateError::NotAuthorized)));
        assert_eq!(block_on(declined.install(job(&f, sha), events())).err(), Some(UpdateError::NotAuthorized));
        assert_eq!(f.read("app/raf.exe").as_deref(), Some("old exe"));
        // Accepted: the step as the elevated program runs it, from its arguments.
        let seen: Arc<Mutex<Vec<std::path::PathBuf>>> = Arc::default();
        let saw = seen.clone();
        let accepted = WindowsZip::with(Arc::new(move |step: &Apply| {
            saw.lock().unwrap().push(step.dir.clone());
            std::fs::set_permissions(&step.dir, std::fs::Permissions::from_mode(0o755)).unwrap();
            match apply::elevated_step(&apply::arguments(step), &step.dir.join(&step.program)) {
                apply::code::DONE => Ok(()),
                code => Err(UpdateError::InstallFailed { code: Some(code as i32), message: String::new() }),
            }
        }));
        let Installed::Restart(Restart::Program { program, .. }) =
            block_on(accepted.install(job(&f, sha), events())).unwrap()
        else {
            panic!("not a restart of the program")
        };
        assert_eq!(program, app.join("raf.exe"));
        assert_eq!(*seen.lock().unwrap(), vec![app.clone()]);
        assert_eq!(f.read("app/raf.exe").as_deref(), Some("new exe"));
    }

    #[test]
    fn only_this_platforms_kinds_have_an_install() {
        let zip = Detected::of(InstallKind::WindowsZip);
        assert_eq!(installer_for(&zip).is_some(), cfg!(windows));
        // A packaged copy is the system's to update.
        assert!(installer_for(&Detected::of(InstallKind::Store("msix".into()))).is_none());
    }
}
