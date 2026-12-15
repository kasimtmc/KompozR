//! (stage 19) Folders watched with inotify, Linux's and Android's (Android's `FileObserver` is inotify):
//! kompoz-ui's [`FolderWatchBackend`]. Each watch has an inotify instance and a thread of its own, which polls it
//! with an eventfd that stops it; a recursive watch watches each folder inside (those created or moved in later
//! too, what they already hold told as created: a folder copied in fills before its watch is there). A move within
//! the watch is a rename (inotify's two halves paired by their cookie); a half alone is a file moved in (created)
//! or out (removed, told once no other half came within 50 ms).

use crate::unix::sys::{
    PollFd, eventfd, eventfd_read, eventfd_write, inotify, inotify_add_watch, inotify_rm_watch, poll,
};
use kompoz_ui::folder_watch::{FolderEvent, FolderEventSink, FolderWatchBackend, FolderWatchError, FolderWatchHandle};
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read};
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// What a folder is watched for: what is created, removed, moved, written and changed in it, and it itself
/// removed or moved.
const MASK: u32 = libc::IN_CREATE
    | libc::IN_DELETE
    | libc::IN_MODIFY
    | libc::IN_ATTRIB
    | libc::IN_MOVED_FROM
    | libc::IN_MOVED_TO
    | libc::IN_DELETE_SELF
    | libc::IN_ONLYDIR
    | libc::IN_EXCL_UNLINK;

/// The inotify backend.
pub struct InotifyBackend;

/// A watch running: its thread stopped (and waited for) as it is dropped.
struct Watch {
    stop: Arc<OwnedFd>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl FolderWatchHandle for Watch {}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = eventfd_write(self.stop.as_fd(), 1);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl FolderWatchBackend for InotifyBackend {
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
        let fd = inotify().map_err(|e| FolderWatchError::of_io(&e, folder))?;
        let mut tree = Tree { fd, root: folder.to_path_buf(), dirs: HashMap::new(), recursive, limited: false };
        tree.add(folder).map_err(|e| FolderWatchError::of_io(&e, folder))?;
        if recursive {
            tree.add_inside(folder, None);
        }
        if tree.limited {
            sink.send(FolderEvent::Overflowed);
        }
        let stop = Arc::new(eventfd().map_err(|e| FolderWatchError::Platform(e.to_string()))?);
        let their_stop = stop.clone();
        let thread = std::thread::Builder::new()
            .name("kompoz-folder-watch".into())
            .spawn(move || run(tree, &their_stop, &sink))
            .map_err(|e| FolderWatchError::Platform(e.to_string()))?;
        Ok(Box::new(Watch { stop, thread: Some(thread) }))
    }
}

/// The folders watched: each watch's descriptor, its folder's path.
struct Tree {
    fd: OwnedFd,
    /// The folder watched.
    root: PathBuf,
    dirs: HashMap<i32, PathBuf>,
    recursive: bool,
    /// A folder couldn't be watched (the system's limit): told as an overflow.
    limited: bool,
}

impl Tree {
    fn add(&mut self, dir: &Path) -> io::Result<()> {
        let wd = inotify_add_watch(self.fd.as_fd(), dir, MASK)?;
        self.dirs.insert(wd, dir.to_path_buf());
        Ok(())
    }

    /// The folders inside `dir` watched, at every depth; what they hold told as created to `sink` if one is given
    /// (a folder that came in after the watch began).
    fn add_inside(&mut self, dir: &Path, sink: Option<&FolderEventSink>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if let Some(s) = sink {
                s.send(FolderEvent::Created(path.clone()));
            }
            // (a link to a folder isn't followed: its target is elsewhere)
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                match self.add(&path) {
                    Ok(()) => self.add_inside(&path, sink),
                    Err(e) if e.raw_os_error() == Some(libc::ENOSPC) => self.limited = true,
                    Err(_) => {} // (gone meanwhile, or not readable)
                }
            }
        }
    }

    /// The watches of `dir` and what is inside it, stopped (it moved out of the watch).
    fn remove_under(&mut self, dir: &Path) {
        let gone: Vec<i32> = self.dirs.iter().filter(|(_, p)| p.starts_with(dir)).map(|(wd, _)| *wd).collect();
        for wd in gone {
            let _ = inotify_rm_watch(self.fd.as_fd(), wd);
            self.dirs.remove(&wd);
        }
    }

    /// The folders watched under `from` now under `to` (moved within the watch).
    fn moved(&mut self, from: &Path, to: &Path) {
        for path in self.dirs.values_mut() {
            if let Ok(rest) = path.strip_prefix(from) {
                *path = if rest.as_os_str().is_empty() { to.to_path_buf() } else { to.join(rest) };
            }
        }
    }
}

/// One `inotify_event`.
struct Raw {
    wd: i32,
    mask: u32,
    cookie: u32,
    name: Vec<u8>,
}

/// The events in `bytes` (`struct inotify_event`s: wd, mask, cookie, len, then len bytes of a NUL-padded name).
fn parse(bytes: &[u8]) -> Vec<Raw> {
    let mut out = Vec::new();
    let mut at = 0;
    let word = |b: &[u8], i: usize| b.get(i..i + 4).map(|w| u32::from_ne_bytes([w[0], w[1], w[2], w[3]]));
    while at + 16 <= bytes.len() {
        let (Some(wd), Some(mask), Some(cookie), Some(len)) =
            (word(bytes, at), word(bytes, at + 4), word(bytes, at + 8), word(bytes, at + 12))
        else {
            break;
        };
        let end = at + 16 + len as usize;
        let Some(name) = bytes.get(at + 16..end) else { break };
        let name = name.split(|b| *b == 0).next().unwrap_or_default().to_vec();
        out.push(Raw { wd: wd as i32, mask, cookie, name });
        at = end;
    }
    out
}

/// The watch's thread: events read and told until it is stopped.
fn run(mut tree: Tree, stop: &OwnedFd, sink: &FolderEventSink) {
    let Ok(dup) = tree.fd.try_clone() else { return };
    let mut file = File::from(dup);
    let mut buffer = vec![0u8; 64 * 1024];
    // The first half of moves: the cookie, the path, whether it is a folder; when it came (ns, the monotonic clock).
    let mut moved_out: Vec<(u32, PathBuf, bool, i64)> = Vec::new();
    loop {
        let mut fds = [PollFd::readable(stop.as_raw_fd()), PollFd::readable(tree.fd.as_raw_fd())];
        let timeout = (!moved_out.is_empty()).then_some(Duration::from_millis(50));
        if poll(&mut fds, timeout).is_err() || sink.is_stopped() {
            return;
        }
        if fds[0].ready {
            let _ = eventfd_read(stop.as_fd());
            return;
        }
        // (moves out whose other half didn't come: out of the watch)
        let now = crate::unix::sys::monotonic_now();
        moved_out.retain(|(_, path, dir, at)| {
            if now - at < 40_000_000 {
                return true;
            }
            if *dir {
                tree.remove_under(path);
            }
            sink.send(FolderEvent::Removed(path.clone()));
            false
        });
        if !fds[1].ready {
            continue;
        }
        let n = match file.read(&mut buffer) {
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock || e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return,
        };
        for raw in parse(&buffer[..n]) {
            handle(&mut tree, raw, sink, &mut moved_out, now);
        }
        if std::mem::take(&mut tree.limited) {
            sink.send(FolderEvent::Overflowed);
        }
    }
}

fn handle(tree: &mut Tree, raw: Raw, sink: &FolderEventSink, moved_out: &mut Vec<(u32, PathBuf, bool, i64)>, now: i64) {
    use std::os::unix::ffi::OsStrExt;
    if raw.mask & libc::IN_Q_OVERFLOW != 0 {
        sink.send(FolderEvent::Overflowed);
        return;
    }
    if raw.mask & libc::IN_IGNORED != 0 {
        tree.dirs.remove(&raw.wd);
        return;
    }
    let Some(dir) = tree.dirs.get(&raw.wd).cloned() else { return };
    let is_dir = raw.mask & libc::IN_ISDIR != 0;
    if raw.mask & libc::IN_DELETE_SELF != 0 {
        // (the watched folder itself: what was inside was told already; a folder inside is told by its parent)
        if dir == tree.root {
            sink.send(FolderEvent::Removed(dir));
        }
        return;
    }
    if raw.name.is_empty() {
        return; // (the folder's own attributes)
    }
    let path = dir.join(std::ffi::OsStr::from_bytes(&raw.name));
    if raw.mask & libc::IN_CREATE != 0 {
        sink.send(FolderEvent::Created(path.clone()));
        if is_dir && tree.recursive {
            came_in(tree, &path, sink);
        }
    } else if raw.mask & libc::IN_DELETE != 0 {
        sink.send(FolderEvent::Removed(path));
    } else if raw.mask & libc::IN_MOVED_FROM != 0 {
        moved_out.push((raw.cookie, path, is_dir, now));
    } else if raw.mask & libc::IN_MOVED_TO != 0 {
        match moved_out.iter().position(|(c, ..)| *c == raw.cookie) {
            Some(i) => {
                let (_, from, _, _) = moved_out.remove(i);
                if is_dir {
                    tree.moved(&from, &path);
                }
                sink.send(FolderEvent::Renamed { from, to: path });
            }
            None => {
                sink.send(FolderEvent::Created(path.clone()));
                if is_dir && tree.recursive {
                    came_in(tree, &path, sink);
                }
            }
        }
    } else if raw.mask & (libc::IN_MODIFY | libc::IN_ATTRIB) != 0 && !is_dir {
        sink.send(FolderEvent::Modified(path));
    }
}

/// A folder created or moved into a recursive watch: watched, and what it already holds told as created.
fn came_in(tree: &mut Tree, path: &Path, sink: &FolderEventSink) {
    match tree.add(path) {
        Ok(()) => tree.add_inside(path, Some(sink)),
        Err(e) if e.raw_os_error() == Some(libc::ENOSPC) => tree.limited = true,
        Err(_) => {}
    }
}

/// Sets the folder watching of the platform: inotify.
pub fn install() {
    kompoz_ui::folder_watch::set_folder_watch_backend(Some(Arc::new(InotifyBackend)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// What the sink was told, waited for until `done` says it is all there (at most 5 s).
    fn told(sink: &FolderEventSink, seen: &mut Vec<FolderEvent>, done: impl Fn(&[FolderEvent]) -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        while !done(seen) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
            seen.extend(sink.take());
        }
    }

    #[test]
    fn inotify_tells_what_happens_in_a_tree() {
        let root = std::env::temp_dir().join(format!("kompoz-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("old")).unwrap();
        let sink = FolderEventSink::detached();
        let watch = InotifyBackend.watch(&root, true, sink.clone()).expect("watched");
        let mut seen = Vec::new();
        std::fs::write(root.join("a.txt"), "1").unwrap();
        std::fs::write(root.join("old").join("b.txt"), "2").unwrap(); // (inside: watched from the start)
        std::fs::rename(root.join("a.txt"), root.join("c.txt")).unwrap();
        std::fs::create_dir(root.join("new")).unwrap();
        std::fs::write(root.join("new").join("d.txt"), "3").unwrap(); // (a folder created later: watched too)
        std::fs::remove_file(root.join("old").join("b.txt")).unwrap();
        let outside = std::env::temp_dir().join(format!("kompoz-watch-out-{}", std::process::id()));
        std::fs::rename(root.join("c.txt"), &outside).unwrap(); // (moved out: removed)
        let has = |s: &[FolderEvent], e: &FolderEvent| s.contains(e);
        let removed_c = FolderEvent::Removed(root.join("c.txt"));
        told(&sink, &mut seen, |s| {
            has(s, &removed_c) && s.iter().any(|e| e.path_ref() == Some(&root.join("new/d.txt")))
        });
        let _ = std::fs::remove_file(&outside);
        assert!(has(&seen, &FolderEvent::Created(root.join("a.txt"))), "{seen:?}");
        assert!(has(&seen, &FolderEvent::Modified(root.join("a.txt"))), "{seen:?}");
        assert!(has(&seen, &FolderEvent::Created(root.join("old/b.txt"))), "{seen:?}");
        assert!(has(&seen, &FolderEvent::Renamed { from: root.join("a.txt"), to: root.join("c.txt") }), "{seen:?}");
        assert!(has(&seen, &FolderEvent::Created(root.join("new"))), "{seen:?}");
        assert!(has(&seen, &FolderEvent::Removed(root.join("old/b.txt"))), "{seen:?}");
        assert!(has(&seen, &removed_c), "{seen:?}");
        // (d.txt: created, or told as there as its folder was watched)
        assert!(
            seen.iter().any(
                |e| matches!(e, FolderEvent::Created(p) | FolderEvent::Modified(p) if *p == root.join("new/d.txt"))
            )
        );
        // A folder renamed: what happens inside it is told at its new path.
        std::fs::rename(root.join("new"), root.join("renamed")).unwrap();
        std::fs::write(root.join("renamed").join("e.txt"), "4").unwrap();
        let e = FolderEvent::Created(root.join("renamed/e.txt"));
        seen.clear();
        told(&sink, &mut seen, |s| has(s, &e));
        assert!(has(&seen, &FolderEvent::Renamed { from: root.join("new"), to: root.join("renamed") }), "{seen:?}");
        assert!(has(&seen, &e), "{seen:?}");
        drop(watch);
        sink.take();
        std::fs::write(root.join("after.txt"), "5").unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert!(sink.take().is_empty(), "nothing once it is dropped");
        // Not recursive: what happens inside a folder isn't told; a file isn't a folder; a missing folder.
        let flat = FolderEventSink::detached();
        let watch = InotifyBackend.watch(&root, false, flat.clone()).expect("watched");
        std::fs::write(root.join("renamed").join("f.txt"), "6").unwrap();
        std::fs::write(root.join("g.txt"), "7").unwrap();
        let g = FolderEvent::Created(root.join("g.txt"));
        let mut seen = Vec::new();
        told(&flat, &mut seen, |s| has(s, &g));
        assert!(!seen.iter().any(|e| e.path_ref() == Some(&root.join("renamed/f.txt"))), "{seen:?}");
        drop(watch);
        let file = InotifyBackend.watch(&root.join("g.txt"), false, FolderEventSink::detached());
        assert!(matches!(file.err(), Some(FolderWatchError::NotFound(_))));
        let missing = InotifyBackend.watch(&root.join("missing"), false, FolderEventSink::detached());
        assert!(matches!(missing.err(), Some(FolderWatchError::NotFound(_))));
        let _ = std::fs::remove_dir_all(&root);
    }
}
