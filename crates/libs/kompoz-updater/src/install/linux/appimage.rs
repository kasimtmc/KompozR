//! The AppImage's install: the verified new AppImage written beside `$APPIMAGE` as `.<name>.new` (mode `0755`,
//! synced), then renamed over it, the folder synced: one atomic step, and **the path is kept** (desktop entries and
//! launchers point at it) though its name may say the old version. A failure before the rename leaves the old one
//! as it was (the `.new` removed); a folder the user can't write is [`UpdateError::NotWritable`] (the card offers
//! the release page). The whole file is downloaded: zsync's deltas come later (updater.md decision 8; the release
//! has the `.zsync` for AppImageUpdate and the launchers already).

use super::io_failure;
use crate::install::{InstallEvents, InstallJob, Installed, Installer};
use crate::kind::Detected;
use crate::restart::Restart;
use crate::state::UpdateError;
use kompoz_http::LocalBoxFuture;
use std::io::Write;
use std::path::{Path, PathBuf};

pub(crate) struct AppImageInstaller;

impl Installer for AppImageInstaller {
    fn install(
        &self,
        job: InstallJob,
        events: InstallEvents,
    ) -> LocalBoxFuture<'static, Result<Installed, UpdateError>> {
        let _ = events;
        Box::pin(async move {
            let image = job.detected.appimage.clone().ok_or(UpdateError::NoAsset)?;
            let file = job.file.clone().ok_or(UpdateError::NoAsset)?;
            let target = image.clone();
            kompoz_coroutines::with_background(move || replace(&file, &target)).await?;
            Ok(Installed::Restart(Restart::Program { program: image, args: job.args }))
        })
    }

    fn clean_up(&self, detected: &Detected) {
        // (a `.new` an interrupted update left: the app was killed mid-copy)
        if let Some(new) = detected.appimage.as_deref().and_then(staged_path) {
            let _ = std::fs::remove_file(new);
        }
    }
}

/// Where the new AppImage is written before it is renamed over `image`: `.<name>.new` beside it.
pub(crate) fn staged_path(image: &Path) -> Option<PathBuf> {
    let name = image.file_name()?.to_string_lossy();
    Some(image.with_file_name(format!(".{name}.new")))
}

/// `new` put in place of `image`, atomically: copied beside it, `0755`, synced, renamed over it, the folder synced.
pub(crate) fn replace(new: &Path, image: &Path) -> Result<(), UpdateError> {
    use std::os::unix::fs::PermissionsExt;
    let dir = image.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let staged = staged_path(image).ok_or_else(|| UpdateError::NotWritable(image.to_path_buf()))?;
    let _ = std::fs::remove_file(&staged);
    let mut out = match std::fs::OpenOptions::new().write(true).create_new(true).open(&staged) {
        Ok(f) => f,
        Err(e) if matches!(e.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem) => {
            return Err(UpdateError::NotWritable(dir.to_path_buf()));
        }
        Err(e) => return Err(io_failure(&staged, e)),
    };
    // (the `.new` removed on any failure from here: the old AppImage untouched)
    let written = (|| {
        let mut input = std::fs::File::open(new).map_err(|e| io_failure(new, e))?;
        std::io::copy(&mut input, &mut out).map_err(|e| io_failure(&staged, e))?;
        out.flush().map_err(|e| io_failure(&staged, e))?;
        out.set_permissions(std::fs::Permissions::from_mode(0o755)).map_err(|e| io_failure(&staged, e))?;
        out.sync_all().map_err(|e| io_failure(&staged, e))?;
        drop(out);
        std::fs::rename(&staged, image).map_err(|e| io_failure(image, e))
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&staged);
        return Err(e);
    }
    // (the rename itself made durable)
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Dir, block_on, events, job, root};
    use super::*;
    use crate::kind::InstallKind;
    use std::os::unix::fs::PermissionsExt;

    fn job_of(dir: &Dir, image: &Path, file: Option<PathBuf>) -> InstallJob {
        let mut detected = Detected::of(InstallKind::AppImage);
        detected.appimage = Some(image.to_path_buf());
        detected.program = Some("/tmp/.mount_Raf/usr/lib/raf/raf".into());
        job(detected, file, dir.path("updates"))
    }

    #[test]
    fn the_appimage_is_replaced_atomically_its_path_kept_and_restarted_from_it() {
        let dir = Dir::new("appimage-replace");
        let image = dir.write("Apps/Raf-0.1.0-x86_64.AppImage", "old", 0o700);
        // (the old AppImage open, as the running one is: it reads on from its own inode)
        let held = std::fs::File::open(&image).unwrap();
        let new = dir.write("updates/raf-0.2.0-linux-x86_64.AppImage", "new version", 0o600);
        let installed =
            block_on(AppImageInstaller.install(job_of(&dir, &image, Some(new.clone())), events().0)).unwrap();
        assert_eq!(std::fs::read_to_string(&image).unwrap(), "new version");
        assert_eq!(std::fs::metadata(&image).unwrap().permissions().mode() & 0o777, 0o755);
        assert!(!dir.path("Apps/.Raf-0.1.0-x86_64.AppImage.new").exists());
        let mut old = String::new();
        std::io::Read::read_to_string(&mut &held, &mut old).unwrap();
        assert_eq!(old, "old", "the running copy's file untouched");
        // No restart by itself: the app's restart() starts $APPIMAGE with the arguments.
        match installed {
            Installed::Restart(Restart::Program { program, args }) => {
                assert_eq!(program, image);
                assert_eq!(args, ["--open", "a b"]);
            }
            _ => panic!("not a restart"),
        }
    }

    #[test]
    fn a_failure_leaves_the_old_appimage_and_no_new_file() {
        let dir = Dir::new("appimage-rollback");
        let image = dir.write("Apps/Raf.AppImage", "old", 0o755);
        // The verified file gone (as a cleaned cache): the copy fails, nothing replaced.
        let missing = dir.path("updates/raf-0.2.0-linux-x86_64.AppImage");
        assert!(matches!(replace(&missing, &image), Err(UpdateError::InstallFailed { .. })));
        assert_eq!(std::fs::read_to_string(&image).unwrap(), "old");
        assert!(!dir.path("Apps/.Raf.AppImage.new").exists());
        // A stale `.new` of an interrupted update: replaced by this one, and removed as the manager starts.
        let new = dir.write("updates/new.AppImage", "new", 0o644);
        dir.write("Apps/.Raf.AppImage.new", "half", 0o644);
        replace(&new, &image).unwrap();
        assert_eq!(std::fs::read_to_string(&image).unwrap(), "new");
        dir.write("Apps/.Raf.AppImage.new", "half", 0o644);
        let mut detected = Detected::of(InstallKind::AppImage);
        detected.appimage = Some(image.clone());
        AppImageInstaller.clean_up(&detected);
        assert!(!dir.path("Apps/.Raf.AppImage.new").exists());
        assert_eq!(std::fs::read_to_string(&image).unwrap(), "new");
    }

    #[test]
    fn a_folder_the_user_cant_write_is_not_writable() {
        if root() {
            println!("  (as root every folder is writable: skipped)");
            return;
        }
        let dir = Dir::new("appimage-readonly");
        let image = dir.write("Apps/Raf.AppImage", "old", 0o755);
        let new = dir.write("updates/new.AppImage", "new", 0o644);
        std::fs::set_permissions(dir.path("Apps"), std::fs::Permissions::from_mode(0o555)).unwrap();
        let result = block_on(AppImageInstaller.install(job_of(&dir, &image, Some(new)), events().0));
        assert!(matches!(result, Err(UpdateError::NotWritable(ref d)) if *d == dir.path("Apps")), "{:?}", result.err());
        assert_eq!(std::fs::read_to_string(&image).unwrap(), "old");
    }
}
