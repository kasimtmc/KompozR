//! (stage 19) Windows' desktop services for kompoz-ui (folders watched are kompoz-folder-watch's): the user's folders (the Known Folders:
//! `SHGetKnownFolderPath`, where the user moved them too), files shown selected in Explorer
//! (`SHOpenFolderAndSelectItems`, a window per folder) and links and files opened (`ShellExecuteExW`, its error
//! telling why not), each on a thread of its own with an apartment of its own. An FFI module: its `unsafe` blocks say
//! why they hold.

#![allow(unsafe_code)]

use super::sys::wide;
use kompoz_ui::shell::{ShellAnswer, ShellBackend, ShellError};
use kompoz_ui::user_dirs::{UserDirectory, UserDirsBackend};
use std::ffi::c_void;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_ASSOCIATION, ERROR_PATH_NOT_FOUND};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Profile,
    FOLDERID_Public, FOLDERID_Templates, FOLDERID_Videos, ILCreateFromPathW, ILFindLastID, ILFree, KF_FLAG_DEFAULT,
    SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, SHGetKnownFolderPath, SHOpenFolderAndSelectItems,
    ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::PCWSTR;

// ---- The user's folders ------------------------------------------------------------------------------------------

/// The Known Folders.
pub struct KnownFolders;

impl UserDirsBackend for KnownFolders {
    fn directory(&self, dir: UserDirectory) -> Option<PathBuf> {
        let id = match dir {
            UserDirectory::Home => FOLDERID_Profile,
            UserDirectory::Desktop => FOLDERID_Desktop,
            UserDirectory::Documents => FOLDERID_Documents,
            UserDirectory::Downloads => FOLDERID_Downloads,
            UserDirectory::Music => FOLDERID_Music,
            UserDirectory::Pictures => FOLDERID_Pictures,
            UserDirectory::Videos => FOLDERID_Videos,
            UserDirectory::Templates => FOLDERID_Templates,
            UserDirectory::Public => FOLDERID_Public,
        };
        // SAFETY: a known folder's id; the path given is freed with CoTaskMemFree once copied.
        unsafe {
            let path = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None).ok()?;
            let text = path.to_string().ok();
            CoTaskMemFree(Some(path.0 as *const c_void));
            text.filter(|t| !t.is_empty()).map(PathBuf::from)
        }
    }
}

// ---- Explorer and the handlers -------------------------------------------------------------------------------------

/// Explorer and `ShellExecuteExW`.
pub struct WindowsShell;

/// `work` on a thread of its own, in an apartment of its own (what the shell's calls want), its result the answer.
fn answered(answer: ShellAnswer, work: impl FnOnce() -> Result<(), ShellError> + Send + 'static) {
    let spawned = std::thread::Builder::new().name("kompoz-shell".into()).spawn(move || {
        // SAFETY: this thread's own apartment, uninitialized below where it was made.
        let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        let result = work();
        if com.is_ok() {
            // SAFETY: balances the CoInitializeEx above, on its thread.
            unsafe { CoUninitialize() };
        }
        answer.give(result);
    });
    if let Err(e) = spawned {
        eprintln!("kompoz: shell: no thread: {e}");
    }
}

/// `paths` shown selected in Explorer: one window per folder they are in.
pub fn show_items(paths: &[PathBuf]) -> Result<(), ShellError> {
    let mut folders: Vec<(PathBuf, Vec<&PathBuf>)> = Vec::new();
    for p in paths {
        let parent = p.parent().unwrap_or(p).to_path_buf();
        match folders.iter_mut().find(|(f, _)| *f == parent) {
            Some((_, items)) => items.push(p),
            None => folders.push((parent, vec![p])),
        }
    }
    for (folder, items) in folders {
        let folder_name = wide(&folder.to_string_lossy());
        // SAFETY: valid wide strings; every ID list made here is freed below, after the call that reads them.
        unsafe {
            let folder_id = ILCreateFromPathW(PCWSTR(folder_name.as_ptr()));
            if folder_id.is_null() {
                return Err(ShellError::NotFound(folder));
            }
            let full: Vec<_> = items
                .iter()
                .map(|p| {
                    let name = wide(&p.to_string_lossy());
                    ILCreateFromPathW(PCWSTR(name.as_ptr()))
                })
                .filter(|id| !id.is_null())
                .collect();
            let children: Vec<_> = full.iter().map(|id| ILFindLastID(*id) as *const _).collect();
            let shown = SHOpenFolderAndSelectItems(folder_id, Some(&children), 0);
            for id in full {
                ILFree(Some(id));
            }
            ILFree(Some(folder_id));
            shown.map_err(|e| ShellError::Failed(e.message()))?;
        }
    }
    Ok(())
}

/// `uri` opened by what Windows has for it (its error read back: no UI of the shell's own).
pub fn open(uri: &str) -> Result<(), ShellError> {
    let (verb, file) = (wide("open"), wide(uri));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: the strings live through the call; no process handle is asked for.
    match unsafe { ShellExecuteExW(&mut info) } {
        Ok(()) => Ok(()),
        Err(e) => Err(match e.code() {
            c if c == ERROR_NO_ASSOCIATION.to_hresult() => ShellError::NoHandler(e.message()),
            c if c == ERROR_FILE_NOT_FOUND.to_hresult() || c == ERROR_PATH_NOT_FOUND.to_hresult() => {
                ShellError::NotFound(PathBuf::from(uri))
            }
            _ => ShellError::Failed(e.message()),
        }),
    }
}

impl ShellBackend for WindowsShell {
    fn show_in_folder(&self, paths: &[PathBuf], answer: ShellAnswer) {
        let paths = paths.to_vec();
        answered(answer, move || show_items(&paths));
    }

    fn open(&self, uri: &str, answer: ShellAnswer) {
        let uri = uri.to_string();
        answered(answer, move || open(&uri));
    }
}

/// Sets Windows' desktop services (on the UI thread).
pub fn install() {
    install_files();
    kompoz_ui::shell::set_shell_backend(Some(Rc::new(WindowsShell)));
}

/// Sets Windows' user folders alone: the files are the machine's, headless too (which opens no Explorer).
pub(crate) fn install_files() {
    kompoz_ui::user_dirs::set_user_dirs_backend(Some(Arc::new(KnownFolders)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_known_folders_are_found() {
        assert!(KnownFolders.directory(UserDirectory::Home).is_some_and(|p| p.is_absolute()));
    }
}
