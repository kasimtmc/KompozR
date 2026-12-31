//! (stage 21) Recent files on Windows ([`ShellRecent`]): the shell's list, `SHAddToRecentDocs` (`SHARD_PATHW`: the
//! Recent folder's shortcut, the app's jump list), read from the Recent folder (`FOLDERID_Recent`): each `.lnk`'s
//! target (`IShellLinkW::GetPath`) and when it was last written. A file taken out is its shortcuts there deleted;
//! the list cleared is `SHAddToRecentDocs` with none, the user's whole list, as Explorer's "Clear" does.
//!
//! An FFI module: each `unsafe` block says why it holds. COM is started on the worker thread for each call.

#![allow(unsafe_code)]

use crate::{RecentEntry, RecentFile, RecentFilesBackend, RecentFilesError, RecentFilesFeature};
use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Recent, IShellLinkW, KF_FLAG_DEFAULT, SHARD_PATHW, SHARD_PIDL, SHAddToRecentDocs, SHGetKnownFolderPath,
    ShellLink,
};
use windows::core::{Interface, PCWSTR};

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain(Some(0)).collect()
}

/// COM started on this thread for a call, ended as it is dropped where this started it.
struct Com(bool);

impl Com {
    fn start() -> Com {
        // SAFETY: matched by CoUninitialize on drop where it succeeded.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        Com(hr.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: COM was started on this thread by `start`.
            unsafe { CoUninitialize() };
        }
    }
}

/// The user's Recent folder.
fn recent_folder() -> Result<PathBuf, RecentFilesError> {
    // SAFETY: the path the call allocates is read, then freed with CoTaskMemFree.
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Recent, KF_FLAG_DEFAULT, None)
            .map_err(|e| RecentFilesError::Failed(format!("no Recent folder: {}", e.message())))?;
        let path = PathBuf::from(OsString::from_wide(p.as_wide()));
        CoTaskMemFree(Some(p.0 as *const _));
        Ok(path)
    }
}

/// A shortcut's target (none where it isn't a file system's: a Control Panel item).
fn target_of(lnk: &Path) -> Option<PathBuf> {
    let lnk_w = wide(lnk.as_os_str());
    // SAFETY: COM is started on this thread; the buffer is as long as said.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(PCWSTR(lnk_w.as_ptr()), STGM_READ).ok()?;
        let mut path = vec![0u16; 1040];
        link.GetPath(&mut path, std::ptr::null_mut(), 0).ok()?;
        let end = path.iter().position(|&c| c == 0).unwrap_or(path.len());
        (end > 0).then(|| PathBuf::from(OsString::from_wide(&path[..end])))
    }
}

/// The Recent folder's shortcuts and their targets.
fn shortcuts() -> Result<Vec<(PathBuf, PathBuf, Option<i64>)>, RecentFilesError> {
    let folder = recent_folder()?;
    let read = match std::fs::read_dir(&folder) {
        Ok(read) => read,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(RecentFilesError::Failed(format!("{}: {e}", folder.display()))),
    };
    let mut out = Vec::new();
    for entry in read.flatten() {
        let lnk = entry.path();
        if !lnk.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
            continue;
        }
        let when = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64);
        if let Some(target) = target_of(&lnk) {
            out.push((lnk, target, when));
        }
    }
    Ok(out)
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.as_os_str().to_string_lossy().to_lowercase() == b.as_os_str().to_string_lossy().to_lowercase()
}

/// The shell's recent documents.
pub(crate) struct ShellRecent;

impl RecentFilesBackend for ShellRecent {
    fn is_available(&self, _: RecentFilesFeature) -> bool {
        true
    }

    fn add(&self, entry: &RecentEntry) -> Result<(), RecentFilesError> {
        let _com = Com::start();
        let path = wide(entry.path.as_os_str());
        // SAFETY: a NUL-terminated wide path, as SHARD_PATHW says.
        unsafe { SHAddToRecentDocs(SHARD_PATHW.0 as u32, Some(path.as_ptr().cast())) };
        Ok(())
    }

    fn list(&self) -> Result<Vec<RecentFile>, RecentFilesError> {
        let _com = Com::start();
        let mut found = shortcuts()?;
        found.sort_by_key(|(_, _, when)| std::cmp::Reverse(*when));
        let mut out: Vec<RecentFile> = Vec::new();
        for (_, path, when) in found {
            if out.iter().any(|f| same_path(&f.path, &path)) {
                continue;
            }
            let mime_type = if path.is_dir() {
                "inode/directory".to_string()
            } else {
                kompoz_mime::guess_content_type_from_name(&path.to_string_lossy()).unwrap_or_default().to_string()
            };
            out.push(RecentFile {
                path,
                mime_type,
                added: None,
                modified: when,
                visited: None,
                applications: Vec::new(),
                groups: Vec::new(),
                is_private: false,
            });
        }
        Ok(out)
    }

    fn remove(&self, path: &Path) -> Result<(), RecentFilesError> {
        let _com = Com::start();
        for (lnk, target, _) in shortcuts()? {
            if same_path(&target, path) {
                std::fs::remove_file(&lnk).map_err(|e| RecentFilesError::Failed(format!("{}: {e}", lnk.display())))?;
            }
        }
        Ok(())
    }

    fn clear(&self) -> Result<(), RecentFilesError> {
        let _com = Com::start();
        // SAFETY: SHARD_PIDL with none: the whole list cleared, as documented.
        unsafe { SHAddToRecentDocs(SHARD_PIDL.0 as u32, None) };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shell's own list for real: only where `KOMPOZ_RECENT_SHELL_TEST=1` says this user's list may be written
    /// (wine's prefix of the test's, a CI runner's), never a developer's own by accident.
    #[test]
    fn a_file_is_noted_in_the_shells_list_read_back_and_taken_out() {
        if std::env::var("KOMPOZ_RECENT_SHELL_TEST").as_deref() != Ok("1") {
            return;
        }
        let dir = std::env::temp_dir().join(format!("kompoz-recent-shell-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("kompoz recent test.txt");
        std::fs::write(&file, "x").unwrap();
        let entry = RecentEntry {
            path: file.clone(),
            mime_type: "text/plain".into(),
            app_name: "test".into(),
            app_exec: "test %u".into(),
            groups: vec![],
            is_private: false,
        };
        let shell = ShellRecent;
        shell.add(&entry).unwrap();
        let listed = shell.list().unwrap();
        let found = listed.iter().find(|f| same_path(&f.path, &file));
        assert!(found.is_some_and(|f| f.mime_type == "text/plain" && f.modified.is_some()), "{listed:?}");
        shell.remove(&file).unwrap();
        assert!(!shell.list().unwrap().iter().any(|f| same_path(&f.path, &file)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
