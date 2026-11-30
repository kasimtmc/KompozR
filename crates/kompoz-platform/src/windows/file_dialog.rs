//! Windows' file dialogs (C++'s platform/windows/file_dialog.cpp): the common item dialogs — IFileOpenDialog for
//! files and folders, IFileSaveDialog —, each on a thread of its own with an apartment of its own (single-threaded,
//! as the dialogs want), owned by the app's window: modal to it while the app goes on drawing on its own thread.
//! Their type box the request's filters (`file_filters`), the folder they open in, a save dialog's name and default
//! extension; the paths chosen (the file system's: no virtual folders' items) handed to `done` from that thread. An
//! FFI module: its `unsafe` blocks say why they hold.

#![allow(unsafe_code)]

use super::file_filters::filters_of;
use super::sys::wide;
use ::windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use ::windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use ::windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use ::windows::Win32::UI::Shell::{
    FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST,
    FOS_PICKFOLDERS, FileOpenDialog, FileSaveDialog, IFileDialog, IFileOpenDialog, IShellItem,
    SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
};
use ::windows::core::{HRESULT, Interface, PCWSTR};
use kompoz_ui::file_dialog::{FileDialogDone, FileDialogKind, FileDialogRequest, FileDialogResult};
use std::ffi::c_void;
use std::sync::{Arc, Mutex};

/// Shows the dialog `request` asks for, owned by the window `owner` (an HWND's value; 0: none), on a thread of its
/// own; `done` called there with what was chosen.
pub fn show(owner: isize, request: FileDialogRequest, done: FileDialogDone) {
    // (kept where a thread that can't be made leaves it, to say so)
    let done = Arc::new(Mutex::new(Some(done)));
    let take = |done: &Mutex<Option<FileDialogDone>>| done.lock().unwrap_or_else(|e| e.into_inner()).take();
    let theirs = done.clone();
    let spawned = std::thread::Builder::new().name("kompoz-file-dialog".into()).spawn(move || {
        // SAFETY: this thread's own apartment, uninitialized below where it was made.
        let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        let result = dialog(owner, &request);
        if com.is_ok() {
            // SAFETY: balances the CoInitializeEx above, on its thread, the dialog's objects released.
            unsafe { CoUninitialize() };
        }
        if let Some(done) = take(&theirs) {
            done(result);
        }
    });
    if let Err(why) = spawned
        && let Some(done) = take(&done)
    {
        done(FileDialogResult::failed(format!("kompoz: Windows' file dialog couldn't be shown ({why})")));
    }
}

/// The dialog, shown and answered (C++'s `show`).
fn dialog(owner: isize, r: &FileDialogRequest) -> FileDialogResult {
    let save = r.kind == FileDialogKind::SaveFile;
    let class = if save { &FileSaveDialog } else { &FileOpenDialog };
    // (IFileSaveDialog and IFileOpenDialog are IFileDialogs: kept as one)
    // SAFETY: COM is initialized on this thread (the caller's apartment); the object is released as it goes.
    let dialog: IFileDialog = match unsafe { CoCreateInstance(class, None, CLSCTX_INPROC_SERVER) } {
        Ok(d) => d,
        Err(_) => return FileDialogResult::failed("kompoz: Windows' file dialog couldn't be made"),
    };
    // SAFETY: the dialog's own calls, before it is shown; the strings they take live across each call.
    unsafe {
        let mut options = dialog.GetOptions().unwrap_or_default() | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST;
        match r.kind {
            FileDialogKind::OpenFiles => {
                options |= FOS_FILEMUSTEXIST;
                if r.multiple {
                    options |= FOS_ALLOWMULTISELECT;
                }
            }
            FileDialogKind::OpenDirectory => options |= FOS_PICKFOLDERS,
            FileDialogKind::SaveFile => options |= FOS_OVERWRITEPROMPT,
        }
        let _ = dialog.SetOptions(options);
        if let Some(title) = &r.title {
            let title = wide(title);
            let _ = dialog.SetTitle(PCWSTR(title.as_ptr()));
        }
        let filters = filters_of(r);
        let texts: Vec<(Vec<u16>, Vec<u16>)> = filters.iter().map(|f| (wide(&f.name), wide(&f.patterns))).collect();
        let specs: Vec<COMDLG_FILTERSPEC> = texts
            .iter()
            .map(|(name, patterns)| COMDLG_FILTERSPEC {
                pszName: PCWSTR(name.as_ptr()),
                pszSpec: PCWSTR(patterns.as_ptr()),
            })
            .collect();
        if !specs.is_empty() {
            let _ = dialog.SetFileTypes(&specs);
        }
        if !r.directory.is_empty() {
            let directory = wide(&r.directory);
            if let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(directory.as_ptr()), None) {
                let _ = dialog.SetFolder(&folder);
            }
        }
        if save {
            if let Some(e) = r.default_extension.as_deref().filter(|e| !e.is_empty()) {
                let e = wide(e);
                let _ = dialog.SetDefaultExtension(PCWSTR(e.as_ptr()));
            }
            let name = wide(&r.save_name());
            let _ = dialog.SetFileName(PCWSTR(name.as_ptr()));
        }
    }
    let owner = (owner != 0).then_some(HWND(owner as *mut c_void));
    // SAFETY: shown modally on this thread (its own message loop until it closes); the owner a window or none.
    if let Err(e) = unsafe { dialog.Show(owner) } {
        if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
            return FileDialogResult::cancelled();
        }
        return FileDialogResult::failed(format!("kompoz: Windows' file dialog failed ({e})"));
    }
    let mut files = Vec::new();
    if r.kind == FileDialogKind::OpenFiles {
        // SAFETY: the dialog closed with a choice: its results are there; each item released as it goes.
        unsafe {
            if let Ok(items) = dialog.cast::<IFileOpenDialog>().and_then(|open| open.GetResults()) {
                for i in 0..items.GetCount().unwrap_or(0) {
                    if let Some(path) = items.GetItemAt(i).ok().and_then(|item| path_of(&item)) {
                        files.push(path);
                    }
                }
            }
        }
    } else {
        // SAFETY: as above, its one result.
        if let Some(path) = unsafe { dialog.GetResult() }.ok().and_then(|item| path_of(&item)) {
            files.push(path);
        }
    }
    FileDialogResult::chosen(files)
}

/// An item's path in the file system (none for what has none).
fn path_of(item: &IShellItem) -> Option<String> {
    // SAFETY: an item the dialog gave; the string it returns is the caller's.
    let path = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }.ok()?;
    if path.is_null() {
        return None;
    }
    // SAFETY: a 0-terminated string, read before it is freed.
    let text = unsafe { path.to_string() }.ok();
    // SAFETY: allocated with CoTaskMemAlloc by GetDisplayName, freed once.
    unsafe { CoTaskMemFree(Some(path.0 as *const c_void)) };
    text.filter(|t| !t.is_empty())
}
