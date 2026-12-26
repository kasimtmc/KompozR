//! The system's time zone followed as it changes (stage 20): `/etc/localtime` (and Debian's `/etc/timezone`) made
//! again — `timedatectl set-timezone` links it anew, an editor writes it — seen through inotify on `/etc`, on a thread
//! of its own that notifies; the platform then has the zone found again
//! ([`set_system_time_zone(None)`](kompoz_runtime::environment::set_system_time_zone)), and what shows times hears
//! of it. (Without it a zone is checked again when it is asked for, at most once a second.)

use super::desktop::Notify;
use super::sys::{self, PollFd};
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::path::Path;
use std::sync::Arc;
use std::thread::JoinHandle;

/// The files of `/etc` the system's zone is read from.
const ZONE_FILES: [&str; 2] = ["localtime", "timezone"];

/// What changes a file of a folder: made, moved in or out, written, removed, its link or its mode changed.
const MASK: u32 = libc::IN_CREATE
    | libc::IN_MOVED_TO
    | libc::IN_MOVED_FROM
    | libc::IN_CLOSE_WRITE
    | libc::IN_DELETE
    | libc::IN_ATTRIB;

/// The watch on `/etc`, its thread.
pub struct ZoneWatch {
    /// What wakes the thread to stop (an eventfd), and the thread.
    thread: Option<(Arc<OwnedFd>, JoinHandle<()>)>,
}

impl ZoneWatch {
    /// Starts watching `folder` (`/etc`); `notify` is called on the thread as a zone file in it changes. None where
    /// it can't be watched.
    pub fn new(folder: &Path, notify: Notify) -> Option<ZoneWatch> {
        let inotify = sys::inotify().ok()?;
        sys::inotify_add_watch(inotify.as_fd(), folder, MASK).ok()?;
        let stop = Arc::new(sys::eventfd().ok()?);
        let wake = stop.clone();
        let thread = std::thread::Builder::new()
            .name("kompoz-zone-watch".into())
            .spawn(move || run(File::from(inotify), &wake, &notify))
            .ok()?;
        Some(ZoneWatch { thread: Some((stop, thread)) })
    }
}

impl Drop for ZoneWatch {
    fn drop(&mut self) {
        if let Some((stop, thread)) = self.thread.take() {
            let _ = sys::eventfd_write(stop.as_fd(), 1);
            let _ = thread.join();
        }
    }
}

/// The thread: inotify's events read until stopped; a zone file's notified once a batch.
fn run(mut inotify: File, stop: &OwnedFd, notify: &Notify) {
    let mut buffer = vec![0u8; 4096];
    loop {
        let mut fds = [PollFd::readable(inotify.as_raw_fd()), PollFd::readable(stop.as_raw_fd())];
        if sys::poll(&mut fds, None).is_err() || fds[1].ready {
            return;
        }
        if !fds[0].ready {
            continue;
        }
        // (non-blocking: nothing more to read is an error, read again after the next poll)
        let n = match inotify.read(&mut buffer) {
            Ok(n) if n > 0 => n,
            _ => continue,
        };
        if names(&buffer[..n]).any(|name| ZONE_FILES.contains(&name)) {
            notify();
        }
    }
}

/// The names in a read of inotify's events (`inotify_event`: wd, mask, cookie, len, then `len` bytes of name,
/// NUL-padded).
fn names(events: &[u8]) -> impl Iterator<Item = &str> {
    const HEADER: usize = std::mem::size_of::<libc::inotify_event>();
    let mut at = 0;
    std::iter::from_fn(move || {
        while at + HEADER <= events.len() {
            let len = u32::from_ne_bytes(events[at + 12..at + 16].try_into().ok()?) as usize;
            let name = events.get(at + HEADER..at + HEADER + len)?;
            at += HEADER + len;
            let name = &name[..name.iter().position(|b| *b == 0).unwrap_or(name.len())];
            if let Ok(name) = std::str::from_utf8(name) {
                return Some(name);
            }
        }
        None
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    #[test]
    fn a_zone_file_made_again_is_told() {
        let folder = std::env::temp_dir().join(format!("kompoz-zone-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let told = Arc::new(AtomicUsize::new(0));
        let t = told.clone();
        let watch = ZoneWatch::new(&folder, Arc::new(move || _ = t.fetch_add(1, Ordering::SeqCst))).expect("watched");
        let wait = |at_least: usize| {
            let until = Instant::now() + Duration::from_secs(5);
            while told.load(Ordering::SeqCst) < at_least && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(10));
            }
            told.load(Ordering::SeqCst)
        };
        // (another file of the folder isn't the zone's)
        std::fs::write(folder.join("hostname"), "a").unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(told.load(Ordering::SeqCst), 0);
        // (as timedatectl does: a new link moved over the old)
        std::os::unix::fs::symlink("/usr/share/zoneinfo/Europe/Istanbul", folder.join(".localtime.new")).unwrap();
        std::fs::rename(folder.join(".localtime.new"), folder.join("localtime")).unwrap();
        assert!(wait(1) >= 1);
        let before = told.load(Ordering::SeqCst);
        std::fs::write(folder.join("timezone"), "Europe/Istanbul\n").unwrap();
        assert!(wait(before + 1) > before);
        drop(watch);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
