//! The distributions' packages' install: the verified file handed to the package manager as root through `pkexec`,
//! a fixed argv whose only variable part is the file's path in the updater's own folder (updater.md section 6):
//!
//! | Kind | Command |
//! |---|---|
//! | pacman | `pkexec pacman -U --noconfirm <file>` |
//! | deb | `pkexec apt-get install -y <file>`; `pkexec dpkg -i <file>` without apt |
//! | rpm | `pkexec dnf install -y --nogpgcheck <file>` (dnf 4 and 5); `pkexec zypper --non-interactive install --allow-unsigned-rpm <file>`; `pkexec rpm -U <file>` |
//!
//! The unsigned-package flags apply to that one local file, which SHA256SUMS and its signature already vouch for
//! (decision 6). The package manager's own transaction is the install's: a failure leaves the old version installed
//! as it was. The program is replaced in place, so the restart starts the same path.

use super::{Tools, arg, text};
use crate::install::{InstallEvents, InstallJob, Installed, Installer};
use crate::kind::InstallKind;
use crate::restart::Restart;
use crate::state::UpdateError;
use kompoz_http::LocalBoxFuture;
use std::ffi::OsString;
use std::path::Path;

pub(crate) struct PackageInstaller {
    pub(crate) tools: Tools,
}

impl Installer for PackageInstaller {
    fn install(
        &self,
        job: InstallJob,
        events: InstallEvents,
    ) -> LocalBoxFuture<'static, Result<Installed, UpdateError>> {
        let _ = events;
        let tools = self.tools.clone();
        Box::pin(async move {
            let file = job.file.clone().ok_or(UpdateError::NoAsset)?;
            let program = job.detected.program.clone().ok_or(UpdateError::NoAsset)?;
            let kind = job.detected.kind.clone();
            kompoz_coroutines::with_background(move || {
                let argv = command(&tools, &kind, &file)?;
                tools.pkexec(&argv)
            })
            .await?;
            Ok(Installed::Restart(Restart::Program { program, args: job.args }))
        })
    }
}

/// The package manager's command (what `pkexec` runs) installing `file` for a copy of `kind`: the first package
/// manager of the kind's that the system has.
pub(crate) fn command(tools: &Tools, kind: &InstallKind, file: &Path) -> Result<Vec<OsString>, UpdateError> {
    let choices: &[(&str, &[&str])] = match kind {
        InstallKind::Pacman => &[("pacman", &["-U", "--noconfirm"])],
        InstallKind::Deb => &[("apt-get", &["install", "-y"]), ("dpkg", &["-i"])],
        InstallKind::Rpm => &[
            ("dnf", &["install", "-y", "--nogpgcheck"]),
            ("zypper", &["--non-interactive", "install", "--allow-unsigned-rpm"]),
            ("rpm", &["-U"]),
        ],
        other => {
            return Err(UpdateError::InstallFailed { code: None, message: format!("{other}: not a package's kind") });
        }
    };
    for (name, args) in choices {
        if let Some(program) = tools.find(name) {
            let mut argv = vec![arg(&program)];
            argv.extend(args.iter().map(|a| text(a)));
            argv.push(arg(file));
            return Ok(argv);
        }
    }
    let names: Vec<&str> = choices.iter().map(|(n, _)| *n).collect();
    Err(UpdateError::InstallFailed { code: None, message: format!("none of {} here", names.join(", ")) })
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Dir, block_on, events, job};
    use super::*;
    use crate::kind::Detected;
    use std::path::PathBuf;

    fn strings(argv: &[OsString]) -> Vec<String> {
        argv.iter().map(|a| a.to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn each_package_managers_fixed_command() {
        let dir = Dir::new("packages-commands");
        let tools = dir.tools();
        let bin = |n: &str| dir.path(&format!("bin/{n}")).to_string_lossy().into_owned();
        let file = PathBuf::from("/home/u/.cache/raf/updates/raf-0.2.0-linux-x86_64.deb");
        let f = file.to_string_lossy().into_owned();
        let none = command(&tools, &InstallKind::Deb, &file);
        assert!(
            matches!(none, Err(UpdateError::InstallFailed { ref message, .. }) if message == "none of apt-get, dpkg here")
        );
        dir.stub("dpkg", "exit 0");
        assert_eq!(strings(&command(&tools, &InstallKind::Deb, &file).unwrap()), [bin("dpkg"), "-i".into(), f.clone()]);
        dir.stub("apt-get", "exit 0");
        assert_eq!(
            strings(&command(&tools, &InstallKind::Deb, &file).unwrap()),
            [bin("apt-get"), "install".into(), "-y".into(), f.clone()]
        );
        dir.stub("rpm", "exit 0");
        assert_eq!(strings(&command(&tools, &InstallKind::Rpm, &file).unwrap()), [bin("rpm"), "-U".into(), f.clone()]);
        dir.stub("zypper", "exit 0");
        assert_eq!(
            strings(&command(&tools, &InstallKind::Rpm, &file).unwrap()),
            [bin("zypper"), "--non-interactive".into(), "install".into(), "--allow-unsigned-rpm".into(), f.clone()]
        );
        dir.stub("dnf", "exit 0");
        assert_eq!(
            strings(&command(&tools, &InstallKind::Rpm, &file).unwrap()),
            [bin("dnf"), "install".into(), "-y".into(), "--nogpgcheck".into(), f.clone()]
        );
        dir.stub("pacman", "exit 0");
        assert_eq!(
            strings(&command(&tools, &InstallKind::Pacman, &file).unwrap()),
            [bin("pacman"), "-U".into(), "--noconfirm".into(), f]
        );
        assert!(command(&tools, &InstallKind::Tar, &file).is_err());
    }

    /// A deb copy's install through the stub pkexec, which runs what it is given (as root would).
    fn install_with(dir: &Dir, pkexec: &str) -> Result<Installed, UpdateError> {
        dir.stub("pkexec", pkexec);
        dir.stub("apt-get", "echo \"$3\" > \"$(dirname \"$0\")/../installed\"");
        let mut detected = Detected::of(InstallKind::Deb);
        detected.program = Some("/usr/lib/raf/raf".into());
        let file = dir.write("updates/raf-0.2.0-linux-x86_64.deb", "deb", 0o644);
        let installer = PackageInstaller { tools: dir.tools() };
        block_on(installer.install(job(detected, Some(file), dir.path("updates")), events().0))
    }

    #[test]
    fn the_install_runs_pkexec_and_maps_its_answers() {
        let dir = Dir::new("packages-install");
        let installed = install_with(&dir, "exec \"$@\"").unwrap();
        let file = dir.path("updates/raf-0.2.0-linux-x86_64.deb").to_string_lossy().into_owned();
        let apt = dir.path("bin/apt-get").to_string_lossy().into_owned();
        assert_eq!(dir.argv("pkexec").unwrap(), [apt, "install".into(), "-y".into(), file.clone()]);
        assert_eq!(std::fs::read_to_string(dir.path("installed")).unwrap().trim(), file);
        // No restart by itself: the program's path, replaced in place, with the arguments.
        match installed {
            Installed::Restart(Restart::Program { program, args }) => {
                assert_eq!(program, PathBuf::from("/usr/lib/raf/raf"));
                assert_eq!(args, ["--open", "a b"]);
            }
            _ => panic!("not a restart"),
        }
        // The prompt dismissed, no agent, the package manager's own failure.
        assert!(matches!(install_with(&dir, "exit 126"), Err(UpdateError::NotAuthorized)));
        assert!(matches!(install_with(&dir, "exit 127"), Err(UpdateError::NoPolkit)));
        let failed = install_with(&dir, "echo 'E: dependency problems' >&2; exit 100");
        assert!(
            matches!(failed, Err(UpdateError::InstallFailed { code: Some(100), ref message }) if message == "E: dependency problems"),
            "{:?}",
            failed.err()
        );
    }
}
