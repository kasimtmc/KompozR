//! (stage 21) The trash on Windows ([`RecycleBin`]): the Recycle Bin, as the Explorer works it — a file or folder
//! deleted with `IFileOperation` and `FOFX_RECYCLEONDELETE` (one operation per path: one that can't be recycled —
//! too big, a drive without a Recycle Bin — is asked about by the system's own dialog, `FOF_WANTNUKEWARNING`, and
//! is [`TrashError::NoTrash`] when the user keeps it); the items listed through the shell's Recycle Bin folder
//! (`FOLDERID_RecycleBinFolder`, every drive's for this user), each one's original place, size and deletion time read
//! from its `$I` file beside its `$R` file ([`crate::recycle_info`]); an item restored by moving its Recycle Bin item
//! back (`IFileOperation::MoveItem`: the Recycle Bin forgets it, as the Explorer's Restore does), deleted for good
//! (`IFileOperation::DeleteItem`), the bin emptied (`SHEmptyRecycleBin`).
//!
//! An FFI module: each `unsafe` block says why it holds. Each call is on a thread of its own, COM started on it as
//! a single-threaded apartment (as the shell's objects want).

#![allow(unsafe_code)]

use crate::recycle_info;
use crate::{TrashBackend, TrashError, TrashFeature, TrashItem};
use kompoz_platform_sys::windows::sys::wide;
use std::path::{Path, PathBuf};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FILEOPERATION_FLAGS, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOCONFIRMMKDIR, FOF_NOERRORUI,
    FOF_SILENT, FOF_WANTNUKEWARNING, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FOLDERID_RecycleBinFolder, FileOperation,
    IEnumShellItems, IFileOperation, IShellItem, KF_FLAG_DEFAULT, SHCreateItemFromParsingName, SHERB_NOCONFIRMATION,
    SHERB_NOPROGRESSUI, SHERB_NOSOUND, SHEmptyRecycleBinW, SHGetKnownFolderItem, SIGDN, SIGDN_DESKTOPABSOLUTEPARSING,
    SIGDN_FILESYSPATH, SIGDN_NORMALDISPLAY,
};
use windows::core::{PCWSTR, PWSTR};

/// `ERROR_CANCELLED` as an HRESULT, and the copy engine's "the user cancelled": the user said no.
const CANCELLED: [i32; 2] = [0x800704C7_u32 as i32, 0x80270000_u32 as i32];

/// The Recycle Bin.
pub(crate) struct RecycleBin;

/// COM, started on this thread for as long as it lives.
struct Com;

impl Com {
    fn start() -> Com {
        // SAFETY: COM started on this thread, once; matched by the guard's CoUninitialize.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        Com
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: COM was started on this thread by `start`.
        unsafe { CoUninitialize() };
    }
}

fn failed(e: windows::core::Error) -> TrashError {
    if CANCELLED.contains(&e.code().0) { TrashError::Cancelled } else { TrashError::Failed(e.message()) }
}

/// A string the shell allocated (CoTaskMemAlloc), read and freed.
fn taken(s: PWSTR) -> String {
    if s.is_null() {
        return String::new();
    }
    // SAFETY: `s` is a NUL-terminated string the call allocated, ours to free once read.
    unsafe {
        let text = s.to_string().unwrap_or_default();
        CoTaskMemFree(Some(s.0 as *const _));
        text
    }
}

fn display_name(item: &IShellItem, how: SIGDN) -> String {
    // SAFETY: a shell item of ours; the name is allocated for us (taken frees it).
    unsafe { item.GetDisplayName(how) }.map(taken).unwrap_or_default()
}

/// The shell item of a path (there).
fn shell_item(path: &Path) -> Result<IShellItem, TrashError> {
    let name = wide(&path.to_string_lossy());
    // SAFETY: `name` is NUL-terminated and outlives the call.
    unsafe { SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None) }.map_err(failed)
}

/// A file operation of these flags.
fn operation(flags: FILEOPERATION_FLAGS) -> Result<IFileOperation, TrashError> {
    // SAFETY: COM is started on this thread (the caller's guard); the class is the shell's.
    let op: IFileOperation = unsafe { CoCreateInstance(&FileOperation, None, CLSCTX_ALL) }.map_err(failed)?;
    // SAFETY: a file operation of ours.
    unsafe { op.SetOperationFlags(flags) }.map_err(failed)?;
    Ok(op)
}

/// The operations done; [`TrashError::Cancelled`] where the user stopped one.
fn perform(op: &IFileOperation) -> Result<(), TrashError> {
    // SAFETY: a file operation of ours, its items given.
    unsafe { op.PerformOperations() }.map_err(failed)?;
    // SAFETY: as above, once performed.
    if unsafe { op.GetAnyOperationsAborted() }.is_ok_and(|b| b.as_bool()) {
        return Err(TrashError::Cancelled);
    }
    Ok(())
}

/// The Recycle Bin's items: each one's shell item, its parsing name (its id) and what its `$I` file says.
fn recycled() -> Result<Vec<(IShellItem, TrashItem)>, TrashError> {
    // SAFETY: the known folder's id is the shell's; no token (this user's).
    let bin: IShellItem =
        unsafe { SHGetKnownFolderItem(&FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT, None) }.map_err(failed)?;
    // SAFETY: the Recycle Bin's shell item; its items' enumerator asked for.
    let all: IEnumShellItems = unsafe { bin.BindToHandler(None, &BHID_EnumItems) }.map_err(failed)?;
    let mut out = Vec::new();
    loop {
        let mut one = [None];
        let mut fetched = 0u32;
        // SAFETY: `one` has room for one item; `fetched` says whether it came.
        let next = unsafe { all.Next(&mut one, Some(&mut fetched)) };
        let item = match (next, one[0].take()) {
            (Ok(()), Some(item)) if fetched == 1 => item,
            _ => break,
        };
        let id = display_name(&item, SIGDN_DESKTOPABSOLUTEPARSING);
        let file = PathBuf::from(display_name(&item, SIGDN_FILESYSPATH));
        let info = file
            .file_name()
            .and_then(|n| recycle_info::info_name_of(&n.to_string_lossy()))
            .and_then(|i| std::fs::read(file.with_file_name(i)).ok())
            .and_then(|bytes| recycle_info::parse(&bytes));
        let is_directory = std::fs::symlink_metadata(&file).is_ok_and(|m| m.is_dir());
        let listed = match info {
            Some(info) => TrashItem {
                id,
                name: info.name().to_string(),
                original_path: Some(PathBuf::from(&info.original)),
                deleted_at: Some(info.deleted_at),
                size: Some(info.size),
                is_directory,
            },
            None => TrashItem {
                id,
                name: display_name(&item, SIGDN_NORMALDISPLAY),
                original_path: None,
                deleted_at: None,
                size: None,
                is_directory,
            },
        };
        out.push((item, listed));
    }
    Ok(out)
}

/// The Recycle Bin's items of `items`, by their ids.
fn find(items: &[TrashItem]) -> Result<Vec<(IShellItem, TrashItem)>, TrashError> {
    let mut all = recycled()?;
    items
        .iter()
        .map(|wanted| {
            let at = all.iter().position(|(_, i)| i.id == wanted.id);
            at.map(|at| all.swap_remove(at)).ok_or_else(|| TrashError::NoSuchItem(wanted.id.clone()))
        })
        .collect()
}

impl TrashBackend for RecycleBin {
    fn is_available(&self, _: TrashFeature) -> bool {
        true
    }

    fn move_to_trash(&self, paths: &[PathBuf]) -> Result<(), TrashError> {
        let _com = Com::start();
        let flags = FOF_ALLOWUNDO
            | FOF_NOCONFIRMATION
            | FOF_SILENT
            | FOF_NOERRORUI
            | FOF_WANTNUKEWARNING
            | FOFX_EARLYFAILURE
            | FOFX_RECYCLEONDELETE;
        for path in paths {
            let op = operation(flags)?;
            let item = shell_item(path)?;
            // SAFETY: a file operation and a shell item of ours; no progress sink.
            unsafe { op.DeleteItem(&item, None) }.map_err(failed)?;
            match perform(&op) {
                // (kept by the user where the system asked whether to delete it for good: it can't be recycled)
                Err(TrashError::Cancelled) if path.exists() => return Err(TrashError::NoTrash(path.clone())),
                done => done?,
            }
        }
        Ok(())
    }

    fn items(&self) -> Result<Vec<TrashItem>, TrashError> {
        let _com = Com::start();
        Ok(crate::latest_first(recycled()?.into_iter().map(|(_, i)| i).collect()))
    }

    fn restore(&self, item: &TrashItem, to: Option<&Path>) -> Result<PathBuf, TrashError> {
        let _com = Com::start();
        let (shell, found) = find(std::slice::from_ref(item))?.remove(0);
        let to = match to.or(found.original_path.as_deref()) {
            Some(to) => to.to_path_buf(),
            None => return Err(TrashError::Failed(format!("{} has no place of its own known", found.name))),
        };
        if std::fs::symlink_metadata(&to).is_ok() {
            return Err(TrashError::AlreadyExists(to));
        }
        let (Some(folder), Some(name)) = (to.parent(), to.file_name()) else {
            return Err(TrashError::Failed(format!("{} is no place for it", to.display())));
        };
        std::fs::create_dir_all(folder).map_err(|e| TrashError::Failed(format!("{}: {e}", folder.display())))?;
        let op = operation(FOF_NOCONFIRMATION | FOF_NOCONFIRMMKDIR | FOF_SILENT | FOF_NOERRORUI)?;
        let destination = shell_item(folder)?;
        let name = wide(&name.to_string_lossy());
        // SAFETY: a file operation and shell items of ours; `name` is NUL-terminated and outlives the operation.
        unsafe { op.MoveItem(&shell, &destination, PCWSTR(name.as_ptr()), None) }.map_err(failed)?;
        perform(&op)?;
        Ok(to)
    }

    fn delete_permanently(&self, items: &[TrashItem]) -> Result<(), TrashError> {
        let _com = Com::start();
        let found = find(items)?;
        let op = operation(FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI)?;
        for (shell, _) in &found {
            // SAFETY: a file operation and a shell item of ours; no progress sink.
            unsafe { op.DeleteItem(shell, None) }.map_err(failed)?;
        }
        perform(&op)
    }

    fn empty(&self) -> Result<(), TrashError> {
        let _com = Com::start();
        // SAFETY: no window, every drive's Recycle Bin (no root path), no question, no progress, no sound.
        let emptied = unsafe {
            SHEmptyRecycleBinW(None, PCWSTR::null(), SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND)
        };
        match emptied {
            Ok(()) => Ok(()),
            // (an empty Recycle Bin answers with an error: empty is what was asked)
            Err(e) => {
                if recycled()?.is_empty() {
                    Ok(())
                } else {
                    Err(failed(e))
                }
            }
        }
    }
}
