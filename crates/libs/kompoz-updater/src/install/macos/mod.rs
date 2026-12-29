//! The macOS app's install (`macos-app`): the release's `.app` — from the packager's zip (`ditto -c -k
//! --keepParent`'s), unpacked here with kompoz-archive, or from its disk image, attached read-only by `hdiutil` and
//! copied with `ditto` — staged next to the running bundle (`<dir>/.<Name>.app.update/`, on its volume), its
//! signature checked against the running app's (valid, and the same Developer ID team, or both ad hoc with the
//! same identifier), then swapped with the running bundle atomically (`renamex_np`'s `RENAME_SWAP`; where the
//! volume can't, two renames, the first undone if the second fails). The running bundle's path is kept (the Dock,
//! Launchpad and Finder point at it); the old bundle stays in the staging folder until the next start removes it.
//! `RestartRequired`: `restart()` runs `open -n` on the bundle, telling the new process the old one's id to wait
//! for (`--env KOMPOZ_UPDATE_WAIT=…`), and this one quits.
//!
//! A translocated copy (Gatekeeper's read-only copy of a quarantined app) isn't `macos-app` (the detection's
//! `SecTranslocateIsTranslocatedURL`): it, and a bundle in a folder the user can't write (`NotWritable`), get the
//! release page.

#[cfg(target_os = "macos")]
mod system;

use crate::install::{InstallEvents, InstallJob, Installed, Installer};
use crate::kind::Detected;
use crate::restart::{Restart, WAIT_VARIABLE};
use crate::state::UpdateError;
use kompoz_http::LocalBoxFuture;
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Why a new bundle's signature isn't taken.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Signature {
    /// Not validly signed (damaged, unsigned, a file changed after signing): what.
    Invalid(String),
    /// Valid, but not by the running app's signer: what.
    OtherSigner(String),
}

/// What the install asks of the system (macOS's own tools; a test's fakes).
pub(crate) trait Tools: Send + Sync {
    /// The `.app` of the disk image `image` copied into the folder `into` (made), the image attached read-only at
    /// `volume` meanwhile: the copy's path.
    fn copy_from_disk_image(&self, image: &Path, volume: &Path, into: &Path) -> Result<PathBuf, String>;
    /// Whether the bundle `new` is validly signed, by the signer of the running bundle `running`.
    fn verify(&self, new: &Path, running: &Path) -> Result<(), Signature>;
    /// `a` and `b` swapped in one step; `Ok(false)` where the volume can't (then two renames do it).
    fn exchange(&self, a: &Path, b: &Path) -> std::io::Result<bool>;
    /// `open` run with `args`: whether it ran and ended well.
    fn open(&self, args: &[OsString]) -> Result<(), String>;
}

/// The macOS app's install.
pub(crate) struct MacosApp {
    tools: Arc<dyn Tools>,
}

impl MacosApp {
    /// The system's.
    #[cfg(target_os = "macos")]
    pub(crate) fn system() -> MacosApp {
        MacosApp { tools: Arc::new(system::System) }
    }

    /// One on `tools` (a test's).
    #[cfg(test)]
    pub(crate) fn with(tools: Arc<dyn Tools>) -> MacosApp {
        MacosApp { tools }
    }
}

/// The staging folder of `bundle` (`/Applications/Raf.app` → `/Applications/.Raf.app.update`): beside it, on its
/// volume, hidden.
pub(crate) fn staging_of(bundle: &Path) -> Option<PathBuf> {
    let name = bundle.file_name()?.to_string_lossy();
    Some(bundle.parent()?.join(format!(".{name}.update")))
}

/// `file` (the release's zip or disk image) staged, checked and swapped with `bundle`.
fn stage_and_swap(tools: &dyn Tools, file: &Path, bundle: &Path) -> Result<(), UpdateError> {
    let parent = bundle.parent().ok_or_else(|| failed(format!("{}: no folder", bundle.display())))?;
    let staging = staging_of(bundle).ok_or_else(|| failed(format!("{}: no name", bundle.display())))?;
    let early = |path: &Path, e: std::io::Error| match e.kind() {
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => UpdateError::NotWritable(parent.to_path_buf()),
        _ => failed(format!("{}: {e}", path.display())),
    };
    if std::fs::symlink_metadata(&staging).is_ok() {
        std::fs::remove_dir_all(&staging).map_err(|e| early(&staging, e))?;
    }
    std::fs::create_dir(&staging).map_err(|e| early(&staging, e))?;
    let is_image = file.extension().is_some_and(|e| e.eq_ignore_ascii_case("dmg"));
    let new = if is_image {
        tools
            .copy_from_disk_image(file, &staging.join("volume"), &staging.join("image"))
            .map_err(|m| failed(format!("the disk image: {m}")))?
    } else {
        unzip(file, &staging.join("unpacked"))?
    };
    check_bundle(&new)?;
    tools.verify(&new, bundle).map_err(|e| match e {
        Signature::Invalid(why) => UpdateError::BadRelease(format!("the new app's signature: {why}")),
        Signature::OtherSigner(_) => UpdateError::ConflictingSignature,
    })?;
    swap(tools, &new, bundle, &staging)
}

fn failed(message: String) -> UpdateError {
    UpdateError::InstallFailed { code: None, message }
}

/// The zip unpacked into `into` (every path kept under it), what macOS's `ditto` adds for other systems removed
/// (`__MACOSX/`, `._<name>` AppleDouble files beside `<name>`): its one `.app`.
fn unzip(file: &Path, into: &Path) -> Result<PathBuf, UpdateError> {
    let archive = |e: kompoz_archive::Error| match e {
        kompoz_archive::Error::Io(m) => failed(m),
        other => UpdateError::BadRelease(other.to_string()),
    };
    let zip = kompoz_archive::zip::ZipReader::open(file).map_err(archive)?;
    zip.extract(into).map_err(archive)?;
    drop(zip);
    let resource_forks = into.join("__MACOSX");
    if resource_forks.is_dir() {
        std::fs::remove_dir_all(&resource_forks).map_err(|e| failed(format!("{}: {e}", resource_forks.display())))?;
    }
    remove_apple_double(into).map_err(|e| failed(format!("{}: {e}", into.display())))?;
    one_app(into)
}

/// The `._<name>` files beside a `<name>` under `dir` removed (links not followed).
fn remove_apple_double(dir: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if kind.is_dir() {
            remove_apple_double(&entry.path())?;
        } else if let Some(of) = name.strip_prefix("._")
            && !of.is_empty()
            && std::fs::symlink_metadata(dir.join(of)).is_ok()
        {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// The one `.app` folder at the top of `dir`.
pub(crate) fn one_app(dir: &Path) -> Result<PathBuf, UpdateError> {
    let apps: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| failed(format!("{}: {e}", dir.display())))?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "app"))
        .collect();
    match apps.as_slice() {
        [one] => Ok(one.clone()),
        _ => Err(UpdateError::BadRelease(format!("{} .app bundles at the top, not one", apps.len()))),
    }
}

/// A bundle's shape: `Contents/Info.plist` and a `Contents/MacOS/` with its program.
fn check_bundle(bundle: &Path) -> Result<(), UpdateError> {
    let contents = bundle.join("Contents");
    let programs = std::fs::read_dir(contents.join("MacOS")).map(|d| d.count()).unwrap_or(0);
    if !contents.join("Info.plist").is_file() || programs == 0 {
        return Err(UpdateError::BadRelease(format!(
            "{}: not an app bundle (no Contents/Info.plist or Contents/MacOS/)",
            bundle.file_name().unwrap_or_default().to_string_lossy()
        )));
    }
    Ok(())
}

/// `new` put at `bundle`'s path, the old bundle into the staging folder: in one step where the volume can, else
/// the old one renamed aside and the new one in (the first undone where the second fails).
fn swap(tools: &dyn Tools, new: &Path, bundle: &Path, staging: &Path) -> Result<(), UpdateError> {
    match tools.exchange(new, bundle) {
        Ok(true) => return Ok(()),
        Ok(false) => {}
        Err(e) => return Err(failed(format!("{} and {}: {e}", new.display(), bundle.display()))),
    }
    let previous = staging.join("previous");
    std::fs::create_dir_all(&previous).map_err(|e| failed(format!("{}: {e}", previous.display())))?;
    let aside = previous.join(bundle.file_name().unwrap_or_default());
    std::fs::rename(bundle, &aside).map_err(|e| failed(format!("{}: {e}", bundle.display())))?;
    if let Err(e) = std::fs::rename(new, bundle) {
        let undone = std::fs::rename(&aside, bundle);
        return Err(failed(match undone {
            Ok(()) => format!("{}: {e}", bundle.display()),
            Err(also) => format!("{}: {e}; putting the old one back: {also}", bundle.display()),
        }));
    }
    Ok(())
}

/// `open`'s arguments for the restart: a new instance of the bundle (`-n`), told the old process's id
/// (`--env`, where `pid` is given), the app's arguments after `--args`.
pub(crate) fn open_arguments(bundle: &Path, pid: Option<u32>, args: &[OsString]) -> Vec<OsString> {
    let mut out: Vec<OsString> = vec!["-n".into()];
    if let Some(pid) = pid {
        out.push("--env".into());
        out.push(format!("{WAIT_VARIABLE}={pid}").into());
    }
    out.push(bundle.as_os_str().to_os_string());
    if !args.is_empty() {
        out.push("--args".into());
        out.extend(args.iter().cloned());
    }
    out
}

/// The restart: `open -n` on the bundle with the old process's id; an `open` that doesn't take `--env` (one
/// older than the platform's oldest macOS should have) without it.
fn restart(tools: &dyn Tools, bundle: &Path, pid: u32, args: &[OsString]) -> Result<(), String> {
    match tools.open(&open_arguments(bundle, Some(pid), args)) {
        Ok(()) => Ok(()),
        Err(first) => tools
            .open(&open_arguments(bundle, None, args))
            .map_err(|second| format!("open -n {}: {first}; without --env: {second}", bundle.display())),
    }
}

impl Installer for MacosApp {
    fn install(
        &self,
        job: InstallJob,
        _events: InstallEvents,
    ) -> LocalBoxFuture<'static, Result<Installed, UpdateError>> {
        let tools = self.tools.clone();
        Box::pin(async move {
            let missing = |what: &str| failed(format!("no {what}"));
            let file = job.file.ok_or_else(|| missing("downloaded file"))?;
            let bundle = job.detected.bundle.ok_or_else(|| missing("app bundle"))?;
            let (worker_tools, worker_bundle) = (tools.clone(), bundle.clone());
            kompoz_coroutines::with_background(move || stage_and_swap(&*worker_tools, &file, &worker_bundle)).await?;
            let (pid, args) = (std::process::id(), job.args);
            Ok(Installed::Restart(Restart::Own(Box::new(move || restart(&*tools, &bundle, pid, &args)))))
        })
    }

    fn clean_up(&self, detected: &Detected) {
        let Some(staging) = detected.bundle.as_deref().and_then(staging_of) else { return };
        kompoz_coroutines::run_in_background(move || {
            if std::fs::symlink_metadata(&staging).is_ok() {
                let _ = std::fs::remove_dir_all(&staging);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppUpdateConfig;
    use crate::install::installer_for;
    use crate::install::windows::tests::{block_on, events, info};
    use crate::kind::InstallKind;
    use kompoz_archive::write::{Entry, Kind};
    use std::sync::Mutex;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let dir = std::env::temp_dir().join(format!("kompoz-updater-mac-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Folder(dir)
        }

        fn write(&self, rel: &str, text: &str) {
            let at = self.0.join(rel);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text).unwrap();
        }

        fn read(&self, rel: &str) -> Option<String> {
            std::fs::read_to_string(self.0.join(rel)).ok()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(self.0.join("Applications"), std::fs::Permissions::from_mode(0o755));
            }
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// What the fake system did, and what it answers.
    #[derive(Default)]
    struct Fake {
        signature: Mutex<Option<Signature>>,
        exchanges: bool,
        opened: Mutex<Vec<Vec<OsString>>>,
        open_fails_with_env: bool,
        verified: Mutex<Vec<(PathBuf, PathBuf)>>,
    }

    impl Tools for Fake {
        fn copy_from_disk_image(&self, image: &Path, volume: &Path, into: &Path) -> Result<PathBuf, String> {
            // ("attached": the image's bundle written into the volume, then copied as ditto would)
            let _ = image;
            std::fs::create_dir_all(volume.join("Raf.app/Contents/MacOS")).unwrap();
            std::fs::write(volume.join("Raf.app/Contents/Info.plist"), "image plist").unwrap();
            std::fs::write(volume.join("Raf.app/Contents/MacOS/raf"), "image program").unwrap();
            let app = one_app(volume).map_err(|e| e.to_string())?;
            let copy = into.join(app.file_name().unwrap());
            std::fs::create_dir_all(copy.join("Contents/MacOS")).unwrap();
            for rel in ["Contents/Info.plist", "Contents/MacOS/raf"] {
                std::fs::copy(app.join(rel), copy.join(rel)).unwrap();
            }
            Ok(copy)
        }

        fn verify(&self, new: &Path, running: &Path) -> Result<(), Signature> {
            self.verified.lock().unwrap().push((new.to_path_buf(), running.to_path_buf()));
            match self.signature.lock().unwrap().take() {
                Some(e) => Err(e),
                None => Ok(()),
            }
        }

        fn exchange(&self, a: &Path, b: &Path) -> std::io::Result<bool> {
            if !self.exchanges {
                return Ok(false);
            }
            // (as RENAME_SWAP does it, in three renames here)
            let between = a.with_extension("between");
            std::fs::rename(a, &between)?;
            std::fs::rename(b, a)?;
            std::fs::rename(&between, b)?;
            Ok(true)
        }

        fn open(&self, args: &[OsString]) -> Result<(), String> {
            self.opened.lock().unwrap().push(args.to_vec());
            if self.open_fails_with_env && args.iter().any(|a| a == "--env") {
                return Err("open: unrecognized option `--env'".into());
            }
            Ok(())
        }
    }

    /// The packager's zip as macOS's ditto writes it: the bundle (a framework's links too) and AppleDouble files.
    fn zip_of(at: &Path, apps: &[&str]) {
        let file = |path: &str, text: &str| Entry {
            path: path.into(),
            kind: Kind::Bytes { mode: 0o644, data: text.as_bytes().to_vec() },
        };
        let dir = |path: &str| Entry { path: path.into(), kind: Kind::Dir };
        let mut entries = vec![dir("__MACOSX"), file("__MACOSX/._Raf.app", "fork")];
        for app in apps {
            let c = format!("{app}/Contents");
            entries.extend([
                dir(app),
                dir(&c),
                file(&format!("{c}/Info.plist"), "new plist"),
                file(&format!("{c}/._Info.plist"), "apple double"),
                dir(&format!("{c}/MacOS")),
                Entry {
                    path: format!("{c}/MacOS/raf"),
                    kind: Kind::Bytes { mode: 0o755, data: b"new program".to_vec() },
                },
                dir(&format!("{c}/Frameworks")),
                dir(&format!("{c}/Frameworks/F.framework")),
                dir(&format!("{c}/Frameworks/F.framework/Versions")),
                dir(&format!("{c}/Frameworks/F.framework/Versions/A")),
                file(&format!("{c}/Frameworks/F.framework/Versions/A/F"), "framework"),
                Entry { path: format!("{c}/Frameworks/F.framework/Versions/Current"), kind: Kind::Symlink("A".into()) },
                file(&format!("{c}/._nothing-beside-it"), "kept"),
            ]);
        }
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        std::fs::write(at, kompoz_archive::write::zip(&entries).unwrap()).unwrap();
    }

    fn old_bundle(f: &Folder) -> PathBuf {
        f.write("Applications/Raf.app/Contents/Info.plist", "old plist");
        f.write("Applications/Raf.app/Contents/MacOS/raf", "old program");
        f.write("Applications/Other.app/Contents/Info.plist", "another app");
        f.0.join("Applications/Raf.app")
    }

    fn job(file: PathBuf, bundle: &Path) -> InstallJob {
        InstallJob {
            file: Some(file),
            sha256: Some([0; 32]),
            info: info(),
            detected: Detected { bundle: Some(bundle.to_path_buf()), ..Detected::of(InstallKind::MacosApp) },
            config: AppUpdateConfig::default(),
            staging: PathBuf::new(),
            args: vec!["--open".into()],
        }
    }

    fn install(fake: &Arc<Fake>, file: PathBuf, bundle: &Path) -> Result<Installed, UpdateError> {
        let installer = MacosApp::with(fake.clone());
        block_on(installer.install(job(file, bundle), events()))
    }

    #[cfg(unix)]
    #[test]
    fn the_zips_app_is_checked_and_swapped_in_and_restarted_through_open() {
        for exchanges in [false, true] {
            let f = Folder::new(if exchanges { "swap-exchange" } else { "swap-renames" });
            let bundle = old_bundle(&f);
            zip_of(&f.0.join("raf.zip"), &["Raf.app"]);
            let fake = Arc::new(Fake { exchanges, ..Fake::default() });
            let Installed::Restart(Restart::Own(start)) = install(&fake, f.0.join("raf.zip"), &bundle).unwrap() else {
                panic!("not macOS's own restart")
            };
            // The new bundle in the old one's path, ditto's extras gone, its links and modes kept.
            assert_eq!(f.read("Applications/Raf.app/Contents/Info.plist").as_deref(), Some("new plist"));
            assert!(!bundle.join("Contents/._Info.plist").exists());
            assert_eq!(f.read("Applications/Raf.app/Contents/._nothing-beside-it").as_deref(), Some("kept"));
            let current = bundle.join("Contents/Frameworks/F.framework/Versions/Current");
            assert_eq!(std::fs::read_link(&current).unwrap(), Path::new("A"));
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(bundle.join("Contents/MacOS/raf")).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o755);
            assert_eq!(f.read("Applications/Other.app/Contents/Info.plist").as_deref(), Some("another app"));
            // Verified against the running bundle, before the swap (the staged copy).
            let verified = fake.verified.lock().unwrap().clone();
            assert_eq!(verified.len(), 1);
            assert_eq!(verified[0].1, bundle);
            assert!(verified[0].0.starts_with(f.0.join("Applications/.Raf.app.update")));
            // The old one kept in the staging folder until the next start.
            let staging = f.0.join("Applications/.Raf.app.update");
            let old_plists: Vec<String> = walk(&staging)
                .into_iter()
                .filter(|p| p.ends_with("Contents/Info.plist"))
                .map(|p| std::fs::read_to_string(p).unwrap())
                .collect();
            assert_eq!(old_plists, ["old plist"]);

            // restart(): open -n with the old process's id, the arguments after --args.
            start().unwrap();
            let opened = fake.opened.lock().unwrap().clone();
            let wait = format!("KOMPOZ_UPDATE_WAIT={}", std::process::id());
            let want: Vec<OsString> =
                vec!["-n".into(), "--env".into(), wait.into(), bundle.clone().into(), "--args".into(), "--open".into()];
            assert_eq!(opened, vec![want]);

            // The next start: the staging folder gone.
            MacosApp::with(fake.clone()).clean_up(&job(PathBuf::new(), &bundle).detected);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while staging.exists() {
                assert!(std::time::Instant::now() < deadline, "never cleaned");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert_eq!(f.read("Applications/Raf.app/Contents/Info.plist").as_deref(), Some("new plist"));
        }
    }

    fn walk(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                out.extend(walk(&path));
            } else {
                out.push(path);
            }
        }
        out
    }

    #[test]
    fn the_disk_images_app_is_copied_out_and_swapped_in() {
        let f = Folder::new("image");
        let bundle = old_bundle(&f);
        f.write("raf.dmg", "a disk image");
        let fake = Arc::new(Fake::default());
        install(&fake, f.0.join("raf.dmg"), &bundle).unwrap();
        assert_eq!(f.read("Applications/Raf.app/Contents/MacOS/raf").as_deref(), Some("image program"));
    }

    #[test]
    fn another_signer_a_bad_signature_or_bundle_change_nothing() {
        let f = Folder::new("refused");
        let bundle = old_bundle(&f);
        zip_of(&f.0.join("raf.zip"), &["Raf.app"]);
        let fake = Arc::new(Fake::default());
        *fake.signature.lock().unwrap() = Some(Signature::OtherSigner("team ABC, not XYZ".into()));
        let e = install(&fake, f.0.join("raf.zip"), &bundle).err().unwrap();
        assert_eq!(e, UpdateError::ConflictingSignature);
        *fake.signature.lock().unwrap() = Some(Signature::Invalid("a sealed resource is missing".into()));
        let e = install(&fake, f.0.join("raf.zip"), &bundle).err().unwrap();
        assert!(matches!(&e, UpdateError::BadRelease(m) if m.contains("sealed resource")), "{e:?}");
        // Two apps, or none, in the zip.
        zip_of(&f.0.join("raf.zip"), &["Raf.app", "Raf Helper.app"]);
        let e = install(&fake, f.0.join("raf.zip"), &bundle).err().unwrap();
        assert!(matches!(&e, UpdateError::BadRelease(m) if m.contains("2 .app")), "{e:?}");
        zip_of(&f.0.join("raf.zip"), &[]);
        let e = install(&fake, f.0.join("raf.zip"), &bundle).err().unwrap();
        assert!(matches!(&e, UpdateError::BadRelease(m) if m.contains("0 .app")), "{e:?}");
        // Not a zip.
        f.write("raf.zip", "not a zip");
        assert!(matches!(install(&fake, f.0.join("raf.zip"), &bundle), Err(UpdateError::BadRelease(_))));
        assert_eq!(f.read("Applications/Raf.app/Contents/Info.plist").as_deref(), Some("old plist"));
        assert!(fake.opened.lock().unwrap().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_the_user_cant_write_is_not_writable() {
        use std::os::unix::fs::PermissionsExt;
        let f = Folder::new("locked");
        let bundle = old_bundle(&f);
        zip_of(&f.0.join("raf.zip"), &["Raf.app"]);
        let applications = f.0.join("Applications");
        std::fs::set_permissions(&applications, std::fs::Permissions::from_mode(0o555)).unwrap();
        if std::fs::write(applications.join("probe"), "").is_ok() {
            return;
        }
        let fake = Arc::new(Fake::default());
        let e = install(&fake, f.0.join("raf.zip"), &bundle).err().unwrap();
        assert_eq!(e, UpdateError::NotWritable(applications));
        assert_eq!(f.read("Applications/Raf.app/Contents/Info.plist").as_deref(), Some("old plist"));
    }

    #[test]
    fn an_open_without_env_restarts_without_it() {
        let fake = Fake { open_fails_with_env: true, ..Fake::default() };
        let bundle = Path::new("/Applications/Raf.app");
        restart(&fake, bundle, 42, &[]).unwrap();
        let opened = fake.opened.lock().unwrap().clone();
        assert_eq!(opened.len(), 2);
        assert_eq!(opened[1], vec![OsString::from("-n"), bundle.into()]);
        assert_eq!(staging_of(bundle).unwrap(), Path::new("/Applications/.Raf.app.update"));
    }

    #[test]
    fn only_macos_has_the_apps_install() {
        assert_eq!(installer_for(&Detected::of(InstallKind::MacosApp)).is_some(), cfg!(target_os = "macos"));
    }

    /// On a Mac (CI's runners): an ad hoc–signed bundle made by codesign, checked against another, tampered with,
    /// swapped in one step, by the system's own tools.
    #[cfg(target_os = "macos")]
    #[test]
    fn real_bundles_signed_ad_hoc() {
        use std::process::Command;
        let f = Folder::new("real");
        let make = |rel: &str, id: &str| {
            let app = f.0.join(rel);
            std::fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
            std::fs::create_dir_all(app.join("Contents/Resources")).unwrap();
            std::fs::copy("/usr/bin/true", app.join("Contents/MacOS/raf")).unwrap();
            std::fs::write(app.join("Contents/Resources/text.txt"), "sealed").unwrap();
            let plist = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
                 \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\
                 <key>CFBundleIdentifier</key><string>{id}</string>\
                 <key>CFBundleExecutable</key><string>raf</string>\
                 <key>CFBundlePackageType</key><string>APPL</string></dict></plist>\n"
            );
            std::fs::write(app.join("Contents/Info.plist"), plist).unwrap();
            let signed = Command::new("codesign").args(["--force", "--sign", "-"]).arg(&app).status().unwrap();
            assert!(signed.success(), "codesign");
            app
        };
        let running = make("Applications/Raf.app", "dev.kompozr.raf");
        let new = make("new/Raf.app", "dev.kompozr.raf");
        let other = make("other/Raf.app", "dev.kompozr.other");
        let tampered = make("tampered/Raf.app", "dev.kompozr.raf");
        std::fs::write(tampered.join("Contents/Resources/text.txt"), "changed").unwrap();
        let system = system::System;
        assert_eq!(system.verify(&new, &running), Ok(()));
        assert!(matches!(system.verify(&other, &running), Err(Signature::OtherSigner(_))));
        assert!(matches!(system.verify(&tampered, &running), Err(Signature::Invalid(_))));
        // The swap in one step (APFS).
        assert!(system.exchange(&new, &running).unwrap(), "swapped in one step");
        // The whole install from ditto's zip.
        let zip = f.0.join("raf.zip");
        let newer = make("newer/Raf.app", "dev.kompozr.raf");
        std::fs::write(newer.join("Contents/Resources/text.txt"), "newer").unwrap();
        let resigned = Command::new("codesign").args(["--force", "--sign", "-"]).arg(&newer).status().unwrap();
        assert!(resigned.success());
        let zipped = Command::new("ditto").args(["-c", "-k", "--keepParent"]).arg(&newer).arg(&zip).status().unwrap();
        assert!(zipped.success());
        let installer = MacosApp::system();
        let Installed::Restart(_) = block_on(installer.install(job(zip, &running), events())).unwrap() else {
            panic!("no restart")
        };
        assert_eq!(f.read("Applications/Raf.app/Contents/Resources/text.txt").as_deref(), Some("newer"));
        assert_eq!(system.verify(&running, &new), Ok(()));
        // Not translocated where it is.
        assert!(!crate::kind::Environment::macos_translocated(&crate::kind::SystemEnvironment, &running));
    }
}
