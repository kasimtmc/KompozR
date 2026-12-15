//! (stage 19) Windows' desktop services for kompoz-ui: folders watched (`ReadDirectoryChangesW` on the folder, a
//! thread of the watch's waiting on it and on its stop event, overlapped), the user's folders (the Known Folders:
//! `SHGetKnownFolderPath`, where the user moved them too), files shown selected in Explorer
//! (`SHOpenFolderAndSelectItems`, a window per folder) and links and files opened (`ShellExecuteExW`, its error
//! telling why not), each on a thread of its own with an apartment of its own. An FFI module: its `unsafe` blocks say
//! why they hold.

#![allow(unsafe_code)]

use super::sys::wide;
use kompoz_ui::folder_watch::{FolderEvent, FolderEventSink, FolderWatchBackend, FolderWatchError, FolderWatchHandle};
use kompoz_ui::shell::{ShellAnswer, ShellBackend, ShellError};
use kompoz_ui::user_dirs::{UserDirectory, UserDirsBackend};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_NO_ASSOCIATION, ERROR_NOTIFY_ENUM_DIR, ERROR_PATH_NOT_FOUND, HANDLE,
    WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ACTION_ADDED, FILE_ACTION_MODIFIED, FILE_ACTION_REMOVED, FILE_ACTION_RENAMED_NEW_NAME,
    FILE_ACTION_RENAMED_OLD_NAME, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY,
    FILE_NOTIFY_CHANGE_ATTRIBUTES, FILE_NOTIFY_CHANGE_CREATION, FILE_NOTIFY_CHANGE_DIR_NAME,
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FILE_SHARE_DELETE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadDirectoryChangesW,
};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Profile,
    FOLDERID_Public, FOLDERID_Templates, FOLDERID_Videos, ILCreateFromPathW, ILFindLastID, ILFree, KF_FLAG_DEFAULT,
    SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, SHGetKnownFolderPath, SHOpenFolderAndSelectItems,
    ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::PCWSTR;

// ---- Folders watched ---------------------------------------------------------------------------------------------

/// `ReadDirectoryChangesW`'s folder watching.
pub struct DirectoryChanges;

/// A handle closed as it is dropped.
struct Owned(HANDLE);

// SAFETY: a kernel handle is the process's, usable from any thread.
unsafe impl Send for Owned {}
// SAFETY: as above; the calls made with it from several threads (SetEvent, CancelIoEx) are thread-safe.
unsafe impl Sync for Owned {}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: a handle this owns, closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// A watch running: its thread stopped (its event set) and waited for as it is dropped.
struct Watch {
    stop: Arc<Owned>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl FolderWatchHandle for Watch {}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: the stop event, alive while `self.stop` is.
        let _ = unsafe { SetEvent(self.stop.0) };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl FolderWatchBackend for DirectoryChanges {
    fn watch(
        &self,
        folder: &Path,
        recursive: bool,
        sink: FolderEventSink,
    ) -> Result<Box<dyn FolderWatchHandle>, FolderWatchError> {
        let meta = std::fs::metadata(folder).map_err(|e| FolderWatchError::of_io(&e, folder))?;
        if !meta.is_dir() {
            return Err(FolderWatchError::NotFound(folder.to_path_buf()));
        }
        let name = wide(&folder.to_string_lossy());
        // SAFETY: a valid wide string; the folder opened for listing, shared with everyone, overlapped.
        let dir = unsafe {
            CreateFileW(
                PCWSTR(name.as_ptr()),
                FILE_LIST_DIRECTORY.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
                None,
            )
        }
        .map_err(|e| FolderWatchError::of_io(&std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF), folder))?;
        let dir = Owned(dir);
        // SAFETY: plain calls: manual-reset events, not set.
        let done = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }.map(Owned);
        // SAFETY: the same.
        let stop = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }.map(Owned);
        let (Ok(done), Ok(stop)) = (done, stop) else {
            return Err(FolderWatchError::Platform("no event for the watch".into()));
        };
        let stop = Arc::new(stop);
        let their_stop = stop.clone();
        let root = folder.to_path_buf();
        // (the first read asked for now: what changes from here on is kept for it, even before its thread runs)
        let mut reader = Reader {
            dir,
            done,
            buffer: vec![0u32; 16 * 1024].into_boxed_slice(),
            overlapped: Box::default(),
            recursive,
        };
        if !reader.read() {
            return Err(FolderWatchError::Platform(std::io::Error::last_os_error().to_string()));
        }
        let thread = std::thread::Builder::new()
            .name("kompoz-folder-watch".into())
            .spawn(move || run(reader, &their_stop, &root, &sink))
            .map_err(|e| FolderWatchError::Platform(e.to_string()))?;
        Ok(Box::new(Watch { stop, thread: Some(thread) }))
    }
}

/// The folder, its read's buffer and its overlapped state (boxed: where the kernel writes stays put), the event the
/// read sets as it completes.
struct Reader {
    dir: Owned,
    done: Owned,
    /// (DWORD-aligned, as ReadDirectoryChangesW wants; 64 KiB: the most it fills over a network share)
    buffer: Box<[u32]>,
    overlapped: Box<OVERLAPPED>,
    recursive: bool,
}

// SAFETY: the handles are the process's; the buffer and the overlapped state are only touched by the thread owning
// the reader (the kernel writes them while a read is pending, which `run` waits for or cancels before they go).
unsafe impl Send for Reader {}

impl Reader {
    /// The next read asked for; whether it was.
    fn read(&mut self) -> bool {
        let filter = FILE_NOTIFY_CHANGE_FILE_NAME
            | FILE_NOTIFY_CHANGE_DIR_NAME
            | FILE_NOTIFY_CHANGE_ATTRIBUTES
            | FILE_NOTIFY_CHANGE_SIZE
            | FILE_NOTIFY_CHANGE_LAST_WRITE
            | FILE_NOTIFY_CHANGE_CREATION;
        *self.overlapped = OVERLAPPED { hEvent: self.done.0, ..Default::default() };
        let bytes = (self.buffer.len() * 4) as u32;
        // SAFETY: the folder's handle, the buffer and the overlapped state outlive the read: it completes or is
        // cancelled (and waited for) before the reader goes (`run`).
        unsafe {
            ReadDirectoryChangesW(
                self.dir.0,
                self.buffer.as_mut_ptr().cast::<c_void>(),
                bytes,
                self.recursive,
                filter,
                None,
                Some(&mut *self.overlapped),
                None,
            )
        }
        .is_ok()
    }
}

/// The watch's thread: the folder's changes read (into a buffer the kernel fills while a read is pending) and told
/// until it is stopped.
fn run(mut reader: Reader, stop: &Owned, root: &Path, sink: &FolderEventSink) {
    let mut renamed_from: Option<PathBuf> = None;
    loop {
        // SAFETY: two events alive through the wait.
        let woke = unsafe { WaitForMultipleObjects(&[reader.done.0, stop.0], false, INFINITE) };
        let mut got = 0u32;
        let (dir, overlapped) = (reader.dir.0, &*reader.overlapped);
        if woke != WAIT_OBJECT_0 {
            // SAFETY: the pending read cancelled, then waited for: the kernel no longer writes the buffer.
            unsafe {
                let _ = CancelIoEx(dir, Some(overlapped));
                let _ = GetOverlappedResult(dir, overlapped, &mut got, true);
            }
            return;
        }
        // SAFETY: the read completed (its event set): its count is read, not waited for.
        let result = unsafe { GetOverlappedResult(dir, overlapped, &mut got, false) };
        match result {
            Err(e) if e.code() == ERROR_NOTIFY_ENUM_DIR.to_hresult() => sink.send(FolderEvent::Overflowed),
            Err(_) => {
                sink.send(FolderEvent::Removed(root.to_path_buf()));
                return;
            }
            Ok(()) if got == 0 => sink.send(FolderEvent::Overflowed), // (more than the buffer held)
            Ok(()) => {
                // SAFETY: the buffer as bytes, `got` of them written by the kernel (no read pending now).
                let bytes = unsafe { std::slice::from_raw_parts(reader.buffer.as_ptr().cast::<u8>(), got as usize) };
                for (action, name) in parse(bytes) {
                    let path = root.join(name);
                    match action {
                        a if a == FILE_ACTION_ADDED.0 => sink.send(FolderEvent::Created(path)),
                        a if a == FILE_ACTION_REMOVED.0 => sink.send(FolderEvent::Removed(path)),
                        a if a == FILE_ACTION_MODIFIED.0 => {
                            if !path.is_dir() {
                                sink.send(FolderEvent::Modified(path));
                            }
                        }
                        a if a == FILE_ACTION_RENAMED_OLD_NAME.0 => renamed_from = Some(path),
                        a if a == FILE_ACTION_RENAMED_NEW_NAME.0 => match renamed_from.take() {
                            Some(from) => sink.send(FolderEvent::Renamed { from, to: path }),
                            None => sink.send(FolderEvent::Created(path)),
                        },
                        _ => {}
                    }
                }
            }
        }
        if !reader.read() {
            sink.send(FolderEvent::Removed(root.to_path_buf())); // (the folder went: nothing to watch)
            return;
        }
    }
}

/// `FILE_NOTIFY_INFORMATION`s: the next one's offset, the action, the name's length in bytes, the name (UTF-16,
/// relative to the folder watched).
fn parse(bytes: &[u8]) -> Vec<(u32, String)> {
    let word = |i: usize| bytes.get(i..i + 4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]));
    let mut out = Vec::new();
    let mut at = 0usize;
    while let (Some(next), Some(action), Some(len)) = (word(at), word(at + 4), word(at + 8)) {
        let Some(name) = bytes.get(at + 12..at + 12 + len as usize) else { break };
        let units: Vec<u16> = name.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        out.push((action, String::from_utf16_lossy(&units)));
        if next == 0 {
            break;
        }
        at += next as usize;
    }
    out
}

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

/// Sets Windows' folder watching and user folders alone: the files are the machine's, headless too (which opens no
/// Explorer).
pub(crate) fn install_files() {
    kompoz_ui::folder_watch::set_folder_watch_backend(Some(Arc::new(DirectoryChanges)));
    kompoz_ui::user_dirs::set_user_dirs_backend(Some(Arc::new(KnownFolders)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn directory_changes_tell_what_happens_in_a_tree() {
        let root = std::env::temp_dir().join(format!("kompoz-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("inner")).unwrap();
        let sink = FolderEventSink::detached();
        let watch = DirectoryChanges.watch(&root, true, sink.clone()).expect("watched");
        std::fs::write(root.join("a.txt"), "1").unwrap();
        std::fs::rename(root.join("a.txt"), root.join("b.txt")).unwrap();
        std::fs::write(root.join("inner").join("c.txt"), "2").unwrap();
        std::fs::remove_file(root.join("b.txt")).unwrap();
        let mut seen = Vec::new();
        let gone = FolderEvent::Removed(root.join("b.txt"));
        let inner = FolderEvent::Created(root.join("inner").join("c.txt"));
        // (wine tells nothing of what is inside a folder: Windows does)
        let wine = super::super::sys::under_wine();
        let end = Instant::now() + Duration::from_secs(5);
        while !(seen.contains(&gone) && (wine || seen.contains(&inner))) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
            seen.extend(sink.take());
        }
        drop(watch);
        assert!(seen.contains(&FolderEvent::Created(root.join("a.txt"))), "{seen:?}");
        assert!(seen.contains(&FolderEvent::Renamed { from: root.join("a.txt"), to: root.join("b.txt") }), "{seen:?}");
        assert!(wine || seen.contains(&inner), "{seen:?}");
        assert!(seen.contains(&gone), "{seen:?}");
        let _ = std::fs::remove_dir_all(&root);
        assert!(KnownFolders.directory(UserDirectory::Home).is_some_and(|p| p.is_absolute()));
    }
}
