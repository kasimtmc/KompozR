//! (stage 19) macOS's desktop services for kompoz-ui: folders watched (FSEvents with file-level events, on a dispatch
//! queue of the watch's), the user's folders (`NSFileManager`'s, a sandboxed app's its container's), files shown
//! selected in Finder (`NSWorkspace`'s `activateFileViewerSelectingURLs`) and links and files opened (`openURL`).
//! An FFI module: its `unsafe` blocks say why they hold.
//!
//! FSEvents tells a path with what happened to it since the last batch (its flags put together): a path removed is
//! removed if it isn't there any more, a rename's two halves come one after the other (the old path, not there; the
//! new one, there), a path created and written is created. It always watches the whole tree: a watch that isn't
//! recursive leaves out what isn't right in the folder.

#![allow(unsafe_code)]

use dispatch2::{DispatchQueue, DispatchRetained};
use kompoz_ui::folder_watch::{FolderEvent, FolderEventSink, FolderWatchBackend, FolderWatchError, FolderWatchHandle};
use kompoz_ui::shell::{ShellAnswer, ShellBackend, ShellError};
use kompoz_ui::user_dirs::{UserDirectory, UserDirsBackend};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{
    NSArray, NSFileManager, NSHomeDirectory, NSSearchPathDirectory, NSSearchPathDomainMask, NSString, NSURL,
};
use std::ffi::{CStr, c_char, c_void};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

// ---- Folders watched ---------------------------------------------------------------------------------------------

type StreamRef = *mut c_void;

#[repr(C)]
struct StreamContext {
    version: isize,
    info: *mut c_void,
    retain: Option<extern "C" fn(*const c_void) -> *const c_void>,
    release: Option<extern "C" fn(*const c_void)>,
    copy_description: Option<extern "C" fn(*const c_void) -> *const c_void>,
}

type StreamCallback = extern "C" fn(
    stream: StreamRef,
    info: *mut c_void,
    count: usize,
    paths: *mut c_void,
    flags: *const u32,
    ids: *const u64,
);

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn FSEventStreamCreate(
        allocator: *const c_void,
        callback: StreamCallback,
        context: *mut StreamContext,
        paths: *const c_void,
        since_when: u64,
        latency: f64,
        flags: u32,
    ) -> StreamRef;
    fn FSEventStreamSetDispatchQueue(stream: StreamRef, queue: *mut c_void);
    fn FSEventStreamStart(stream: StreamRef) -> u8;
    fn FSEventStreamStop(stream: StreamRef);
    fn FSEventStreamInvalidate(stream: StreamRef);
    fn FSEventStreamRelease(stream: StreamRef);
}

const SINCE_NOW: u64 = u64::MAX;
const CREATE_NO_DEFER: u32 = 0x2;
const CREATE_WATCH_ROOT: u32 = 0x4;
const CREATE_FILE_EVENTS: u32 = 0x10;
const MUST_SCAN_SUB_DIRS: u32 = 0x1;
const USER_DROPPED: u32 = 0x2;
const KERNEL_DROPPED: u32 = 0x4;
const ROOT_CHANGED: u32 = 0x20;
const ITEM_CREATED: u32 = 0x100;
const ITEM_REMOVED: u32 = 0x200;
const ITEM_INODE_META_MOD: u32 = 0x400;
const ITEM_RENAMED: u32 = 0x800;
const ITEM_MODIFIED: u32 = 0x1000;
const ITEM_FINDER_INFO_MOD: u32 = 0x2000;
const ITEM_CHANGE_OWNER: u32 = 0x4000;
const ITEM_XATTR_MOD: u32 = 0x8000;

/// What the stream's callback is given: where it tells, what it watches.
struct Watched {
    sink: FolderEventSink,
    root: PathBuf,
    recursive: bool,
}

/// FSEvents' folder watching.
pub struct FsEvents;

/// A stream running on its queue: stopped, its callbacks done (the queue drained), then released, as it is dropped.
struct Stream {
    stream: StreamRef,
    queue: DispatchRetained<DispatchQueue>,
    watched: *mut Watched,
}

// SAFETY: FSEventStream's functions may be called from any thread; `watched` is only read on the stream's queue,
// and freed after it is drained.
unsafe impl Send for Stream {}

impl FolderWatchHandle for Stream {}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: the stream made in `watch`, stopped and invalidated once; after the queue is drained no callback
        // runs, so `watched` (made by Box::into_raw there) is freed last.
        unsafe {
            FSEventStreamStop(self.stream);
            FSEventStreamInvalidate(self.stream);
            self.queue.exec_sync(|| {});
            FSEventStreamRelease(self.stream);
            drop(Box::from_raw(self.watched));
        }
    }
}

impl FolderWatchBackend for FsEvents {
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
        // (the paths it tells are the real ones: /private/var for /var)
        let root = folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf());
        let paths = NSArray::from_retained_slice(&[NSString::from_str(&root.to_string_lossy())]);
        let watched = Box::into_raw(Box::new(Watched { sink, root, recursive }));
        let mut context =
            StreamContext { version: 0, info: watched.cast(), retain: None, release: None, copy_description: None };
        let flags = CREATE_FILE_EVENTS | CREATE_NO_DEFER | CREATE_WATCH_ROOT;
        // SAFETY: an NSArray of NSStrings is a CFArray of CFStrings (toll-free bridged); the context is copied by
        // the call; `watched` lives until the stream is released (`Stream`'s drop).
        let stream = unsafe {
            FSEventStreamCreate(
                std::ptr::null(),
                callback,
                &mut context,
                (&*paths as *const NSArray<NSString>).cast(),
                SINCE_NOW,
                0.05,
                flags,
            )
        };
        if stream.is_null() {
            // SAFETY: made above by Box::into_raw, given to no stream.
            drop(unsafe { Box::from_raw(watched) });
            return Err(FolderWatchError::Platform("FSEvents made no stream".into()));
        }
        let queue = DispatchQueue::new("dev.kompozr.folder-watch", None);
        // SAFETY: the stream just made; the queue outlives it (`Stream` holds both).
        let started = unsafe {
            FSEventStreamSetDispatchQueue(stream, (&*queue as *const DispatchQueue).cast_mut().cast());
            FSEventStreamStart(stream) != 0
        };
        let handle = Stream { stream, queue, watched };
        if !started {
            return Err(FolderWatchError::Platform("FSEvents didn't start the stream".into()));
        }
        Ok(Box::new(handle))
    }
}

/// FSEvents' batch, on the stream's queue.
extern "C" fn callback(
    _: StreamRef,
    info: *mut c_void,
    count: usize,
    paths: *mut c_void,
    flags: *const u32,
    _: *const u64,
) {
    if count == 0 {
        return;
    }
    // SAFETY: `info` is the `Watched` the stream was made with, alive while it runs; `paths` is `count` C strings
    // and `flags` `count` flags (the stream wasn't asked for CF types), valid through the callback.
    let (watched, paths, flags) = unsafe {
        (
            &*info.cast::<Watched>(),
            std::slice::from_raw_parts(paths.cast::<*const c_char>(), count),
            std::slice::from_raw_parts(flags, count),
        )
    };
    let batch: Vec<(PathBuf, u32)> = paths
        .iter()
        // SAFETY: each a NUL-terminated string FSEvents gave.
        .map(|p| PathBuf::from(unsafe { CStr::from_ptr(*p) }.to_string_lossy().into_owned()))
        .zip(flags.iter().copied())
        .collect();
    for event in events(&batch, &watched.root, watched.recursive) {
        watched.sink.send(event);
    }
}

/// A batch's paths and flags as kompoz-ui's events (module docs).
fn events(batch: &[(PathBuf, u32)], root: &Path, recursive: bool) -> Vec<FolderEvent> {
    let mut out = Vec::new();
    let inside = |p: &Path| p != root && (recursive || p.parent() == Some(root));
    let mut i = 0;
    while i < batch.len() {
        let (path, f) = (&batch[i].0, batch[i].1);
        i += 1;
        if f & (MUST_SCAN_SUB_DIRS | USER_DROPPED | KERNEL_DROPPED) != 0 {
            out.push(FolderEvent::Overflowed);
            continue;
        }
        if f & ROOT_CHANGED != 0 {
            if !root.exists() {
                out.push(FolderEvent::Removed(root.to_path_buf()));
            }
            continue;
        }
        let exists = path.symlink_metadata().is_ok();
        if f & ITEM_RENAMED != 0 {
            // (the other half next, the old path first)
            if !exists
                && let Some((to, g)) = batch.get(i)
                && g & ITEM_RENAMED != 0
                && to.symlink_metadata().is_ok()
            {
                i += 1;
                match (inside(path), inside(to)) {
                    (true, true) => out.push(FolderEvent::Renamed { from: path.clone(), to: to.clone() }),
                    (true, false) => out.push(FolderEvent::Removed(path.clone())),
                    (false, true) => out.push(FolderEvent::Created(to.clone())),
                    (false, false) => {}
                }
                continue;
            }
            if inside(path) {
                out.push(if exists { FolderEvent::Created(path.clone()) } else { FolderEvent::Removed(path.clone()) });
            }
            continue;
        }
        if !inside(path) {
            continue;
        }
        if f & ITEM_REMOVED != 0 && !exists {
            out.push(FolderEvent::Removed(path.clone()));
        } else if f & ITEM_CREATED != 0 && exists {
            out.push(FolderEvent::Created(path.clone()));
            if f & ITEM_MODIFIED != 0 {
                out.push(FolderEvent::Modified(path.clone()));
            }
        } else if f & (ITEM_MODIFIED | ITEM_INODE_META_MOD | ITEM_XATTR_MOD | ITEM_CHANGE_OWNER | ITEM_FINDER_INFO_MOD)
            != 0
            && exists
            && !path.is_dir()
        {
            out.push(FolderEvent::Modified(path.clone()));
        }
    }
    out
}

// ---- The user's folders ------------------------------------------------------------------------------------------

/// `NSFileManager`'s folders.
pub struct SearchPaths;

impl UserDirsBackend for SearchPaths {
    fn directory(&self, dir: UserDirectory) -> Option<PathBuf> {
        let which = match dir {
            UserDirectory::Home => return Some(PathBuf::from(NSHomeDirectory().to_string())),
            UserDirectory::Templates => return None,
            UserDirectory::Desktop => NSSearchPathDirectory::DesktopDirectory,
            UserDirectory::Documents => NSSearchPathDirectory::DocumentDirectory,
            UserDirectory::Downloads => NSSearchPathDirectory::DownloadsDirectory,
            UserDirectory::Music => NSSearchPathDirectory::MusicDirectory,
            UserDirectory::Pictures => NSSearchPathDirectory::PicturesDirectory,
            UserDirectory::Videos => NSSearchPathDirectory::MoviesDirectory,
            UserDirectory::Public => NSSearchPathDirectory::SharedPublicDirectory,
        };
        let urls =
            NSFileManager::defaultManager().URLsForDirectory_inDomains(which, NSSearchPathDomainMask::UserDomainMask);
        urls.firstObject().and_then(|u| u.path()).map(|p| PathBuf::from(p.to_string()))
    }
}

// ---- Finder and the handlers -------------------------------------------------------------------------------------

/// `NSWorkspace`.
pub struct Workspace;

impl ShellBackend for Workspace {
    fn show_in_folder(&self, paths: &[PathBuf], answer: ShellAnswer) {
        let urls: Vec<_> =
            paths.iter().map(|p| NSURL::fileURLWithPath(&NSString::from_str(&p.to_string_lossy()))).collect();
        NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&urls));
        answer.give(Ok(()));
    }

    fn open(&self, uri: &str, answer: ShellAnswer) {
        let is_path = !uri.contains(':') || uri.starts_with('/');
        if is_path && !Path::new(uri).exists() {
            answer.give(Err(ShellError::NotFound(PathBuf::from(uri))));
            return;
        }
        let opened = super::services::open_uri(uri);
        answer.give(if opened { Ok(()) } else { Err(ShellError::NoHandler(format!("nothing opens {uri}"))) });
    }
}

/// Sets macOS's desktop services (on the main thread).
pub fn install() {
    install_files();
    kompoz_ui::shell::set_shell_backend(Some(Rc::new(Workspace)));
}

/// Sets macOS's folder watching and user folders alone: the files are the machine's, headless too (which opens no
/// Finder).
pub(crate) fn install_files() {
    kompoz_ui::folder_watch::set_folder_watch_backend(Some(Arc::new(FsEvents)));
    kompoz_ui::user_dirs::set_user_dirs_backend(Some(Arc::new(SearchPaths)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn fsevents_tell_what_happens_in_a_tree() {
        let base = std::env::temp_dir().join(format!("kompoz-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("inner")).unwrap();
        let root = base.canonicalize().unwrap();
        let sink = FolderEventSink::detached();
        let watch = FsEvents.watch(&root, true, sink.clone()).expect("watched");
        std::thread::sleep(Duration::from_millis(200)); // (FSEvents starts telling a moment after)
        std::fs::write(root.join("a.txt"), "1").unwrap();
        std::fs::write(root.join("inner").join("c.txt"), "2").unwrap();
        std::fs::remove_file(root.join("a.txt")).unwrap();
        let mut seen = Vec::new();
        let c = root.join("inner").join("c.txt");
        let end = Instant::now() + Duration::from_secs(10);
        while !seen.iter().any(|e: &FolderEvent| e.path_ref() == Some(&c)) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
            seen.extend(sink.take());
        }
        drop(watch);
        assert!(seen.iter().any(|e| e.path_ref() == Some(&c)), "{seen:?}");
        let _ = std::fs::remove_dir_all(&base);
        assert!(SearchPaths.directory(UserDirectory::Home).is_some_and(|p| p.is_absolute()));
        assert!(SearchPaths.directory(UserDirectory::Pictures).is_some_and(|p| p.ends_with("Pictures")));
    }

    #[test]
    fn a_batch_comes_to_events() {
        let root = std::env::temp_dir();
        let gone = root.join("kompoz-no-such-file-a");
        let there = root.clone();
        let batch = [(gone.clone(), ITEM_RENAMED), (there.join("x"), ITEM_RENAMED)];
        // (the second half isn't there either: each told alone)
        assert_eq!(
            events(&batch, &root, true),
            [FolderEvent::Removed(gone.clone()), FolderEvent::Removed(there.join("x"))]
        );
        assert_eq!(events(&[(gone.clone(), KERNEL_DROPPED)], &root, true), [FolderEvent::Overflowed]);
        assert!(events(&[(root.join("a/b"), ITEM_REMOVED)], &root, false).is_empty(), "not right in the folder");
    }
}
