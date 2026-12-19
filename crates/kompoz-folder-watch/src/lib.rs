//! KompozR's folder watching, a KompozR library: the files created, removed, renamed and changed in a folder told to
//! the app, on the UI thread, a burst of them at once (KompozR's own: Compose has none; Android's `FileObserver`,
//! Java's `WatchService`, .NET's `FileSystemWatcher` are its kind).
//!
//! ```text
//! FolderWatchEffect(path = picturesDir, recursive = true) { events ->
//!     if (events.any { it is FolderEvent.Overflowed }) gallery.rescan() else gallery.apply(events)
//! }
//! ```
//!
//! [`FolderWatchEffect`] watches while it is composed; [`FolderWatcher`] is the same for code outside a composition
//! (a view model's), watching until it is [`stop`](FolderWatcher::stop)ped or dropped. The events of a burst are
//! put together ([`FolderWatchOptions::debounce_ms`] after the first, longer while more keep coming, never more than
//! four times that): a file written in pieces is one [`Modified`](FolderEvent::Modified), one created and written one
//! [`Created`](FolderEvent::Created), one created and removed nothing at all. Paths are the folder's joined with the
//! names inside it.
//!
//! What watches is the platform's ([`FolderWatchBackend`]), this library's own backends, set by its installer as a
//! platform starts (the headless one too: the files are the machine's): inotify on Linux and Android (Android's
//! `FileObserver` is inotify), `ReadDirectoryChangesW` on Windows, FSEvents on macOS (file-level events).
//! A recursive watch on Linux and Android watches each folder inside (folders created later included; a tree larger
//! than the system's `max_user_watches` is watched as far as it allows: an [`Overflowed`](FolderEvent::Overflowed) is
//! told). The web has none ([`FolderWatchError::Unsupported`]). See docs/limits.md.
//!
//! Tests set their own backend ([`set_folder_watch_backend`]) and tell its events through the [`FolderEventSink`] it
//! was given.
//!
//! (stage 20 U2) A KompozR library: the umbrella `kompoz` links it (`kompoz::folder_watch`, its names in the prelude);
//! an app on the crates directly names it once: `kompoz_platform::link_libraries!(kompoz_folder_watch);`.

// The platforms' backends (stage 20 WP4: kompoz-platform's until then).
#[cfg(any(target_os = "linux", target_os = "android"))]
mod inotify;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

// (stage 20) The library's installer: the platform's folder watching set as a platform starts (none on the web).
fn start(_: &kompoz_platform_sys::library::Start) {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    inotify::install();
    #[cfg(target_os = "macos")]
    macos::install();
    #[cfg(windows)]
    windows::install();
}

kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-folder-watch").on_start(start));

use kompoz_coroutines::{CoroutineScope, Dispatcher, delay_ms};
use kompoz_runtime::{DisposableEffect, State, kompozable, on_dispose, remember_updated_state};
use std::cell::RefCell;
use std::fmt;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::rc::Rc;
use std::sync::{Arc, Mutex, RwLock};
use std::task::{Context, Poll, Waker};

/// What happened in a watched folder.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum FolderEvent {
    /// A file or a folder was created (or moved in from outside the watch).
    ///
    /// Kotlin: `FolderEvent.Created(path: String)`
    Created(PathBuf),
    /// A file or a folder was removed (or moved out of the watch).
    ///
    /// Kotlin: `FolderEvent.Removed(path: String)`
    Removed(PathBuf),
    /// A file's content (or its attributes) changed.
    ///
    /// Kotlin: `FolderEvent.Modified(path: String)`
    Modified(PathBuf),
    /// A file or a folder was renamed, or moved within the watch.
    ///
    /// Kotlin: `FolderEvent.Renamed(from: String, to: String)`
    Renamed { from: PathBuf, to: PathBuf },
    /// Events were lost (the system's queue filled up, a folder couldn't be watched): what the app knows of the
    /// folder may be out of date — it reads it again.
    ///
    /// Kotlin: `FolderEvent.Overflowed`
    Overflowed,
}

impl FolderEvent {
    /// The path it is about (a rename's new one; none for an overflow).
    pub fn path_ref(&self) -> Option<&Path> {
        match self {
            FolderEvent::Created(p) | FolderEvent::Removed(p) | FolderEvent::Modified(p) => Some(p),
            FolderEvent::Renamed { to, .. } => Some(to),
            FolderEvent::Overflowed => None,
        }
    }

    /// The path it is about as text, as Kotlin's `event.path` reads it (a rename's new one; empty for an overflow).
    ///
    /// Kotlin: `path`
    pub fn path(&self) -> String {
        self.path_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
    }

    /// Where a rename came from, as text (Kotlin's `event.from`; another event's path).
    ///
    /// Kotlin: `from`
    pub fn from(&self) -> String {
        match self {
            FolderEvent::Renamed { from, .. } => from.to_string_lossy().into_owned(),
            _ => self.path(),
        }
    }

    /// Where a rename went, as text (Kotlin's `event.to`; another event's path).
    ///
    /// Kotlin: `to`
    pub fn to(&self) -> String {
        self.path()
    }
}

/// Why a folder can't be watched.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum FolderWatchError {
    /// The platform watches no folders (the web), or no backend was set.
    Unsupported,
    /// The folder isn't there, or isn't a folder.
    NotFound(PathBuf),
    /// The app may not read it.
    PermissionDenied(PathBuf),
    /// The system's limit on watches was reached (Linux's `max_user_watches`).
    LimitReached,
    /// What the system said otherwise, in its words.
    Platform(String),
}

impl fmt::Display for FolderWatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FolderWatchError::Unsupported => f.write_str("folders can't be watched here"),
            FolderWatchError::NotFound(p) => write!(f, "{} is no folder", p.display()),
            FolderWatchError::PermissionDenied(p) => write!(f, "{} may not be read", p.display()),
            FolderWatchError::LimitReached => f.write_str("the system watches no more folders"),
            FolderWatchError::Platform(why) => write!(f, "the folder can't be watched: {why}"),
        }
    }
}

impl std::error::Error for FolderWatchError {}

impl FolderWatchError {
    /// The error an I/O error on `path` is.
    pub fn of_io(e: &std::io::Error, path: &Path) -> FolderWatchError {
        match e.kind() {
            std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory => {
                FolderWatchError::NotFound(path.to_path_buf())
            }
            std::io::ErrorKind::PermissionDenied => FolderWatchError::PermissionDenied(path.to_path_buf()),
            _ if e.raw_os_error() == Some(28) => FolderWatchError::LimitReached, // ENOSPC: max_user_watches
            _ => FolderWatchError::Platform(e.to_string()),
        }
    }
}

/// How a folder is watched.
///
/// Kotlin: `FolderWatchOptions(recursive: Boolean = false, debounceMs: Long = 100)`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FolderWatchOptions {
    /// The folders inside too, at every depth.
    pub recursive: bool,
    /// How long after an event the burst it starts is told (0: each batch the system gives, at once).
    pub debounce_ms: u64,
}

impl Default for FolderWatchOptions {
    fn default() -> FolderWatchOptions {
        FolderWatchOptions { recursive: false, debounce_ms: 100 }
    }
}

// ---- The platform's contract ----------------------------------------------------------------------------------------

/// What happens before it is told.
struct Pending {
    events: Vec<FolderEvent>,
    waker: Option<Waker>,
    /// Bumped at each event (what the debounce waits for to stop moving).
    count: u64,
    stopped: bool,
}

/// Where a backend tells a watch's events, from any thread (its own). Clones are the same sink.
#[derive(Clone)]
pub struct FolderEventSink(Arc<Mutex<Pending>>);

impl FolderEventSink {
    fn new() -> FolderEventSink {
        FolderEventSink(Arc::new(Mutex::new(Pending { events: Vec::new(), waker: None, count: 0, stopped: false })))
    }

    /// A sink of its own, with what is sent to it read back by [`take`](Self::take) (a backend's tests).
    pub fn detached() -> FolderEventSink {
        FolderEventSink::new()
    }

    /// `event` happened.
    pub fn send(&self, event: FolderEvent) {
        let waker = {
            let mut p = self.0.lock().unwrap_or_else(|e| e.into_inner());
            if p.stopped {
                return;
            }
            p.events.push(event);
            p.count += 1;
            p.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    }

    /// Whether the watch was stopped (a backend's thread ends on it).
    pub fn is_stopped(&self) -> bool {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).stopped
    }

    /// What was sent and not told yet, taken.
    pub fn take(&self) -> Vec<FolderEvent> {
        std::mem::take(&mut self.0.lock().unwrap_or_else(|e| e.into_inner()).events)
    }

    fn stop(&self) {
        let waker = {
            let mut p = self.0.lock().unwrap_or_else(|e| e.into_inner());
            p.stopped = true;
            p.events.clear();
            p.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    }

    fn count(&self) -> u64 {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).count
    }

    /// Waits until there is something to tell (or the watch stopped: false).
    fn ready(&self) -> impl Future<Output = bool> + '_ {
        struct Ready<'a>(&'a FolderEventSink);
        impl Future for Ready<'_> {
            type Output = bool;
            fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<bool> {
                let mut p = self.0.0.lock().unwrap_or_else(|e| e.into_inner());
                if p.stopped {
                    Poll::Ready(false)
                } else if !p.events.is_empty() {
                    Poll::Ready(true)
                } else {
                    p.waker = Some(cx.waker().clone());
                    Poll::Pending
                }
            }
        }
        Ready(self)
    }
}

/// A watch a backend started: dropping it stops it (its thread ends, its system handles are closed).
pub trait FolderWatchHandle: Send {}

/// A platform's folder watching ([`set_folder_watch_backend`]).
pub trait FolderWatchBackend: Send + Sync {
    /// Starts watching `folder` (the folders inside too if `recursive`), telling `sink` what happens in it from a
    /// thread of its own (or the system's), the paths `folder`'s joined with the names inside; the watch lasts as
    /// long as the handle given.
    fn watch(
        &self,
        folder: &Path,
        recursive: bool,
        sink: FolderEventSink,
    ) -> Result<Box<dyn FolderWatchHandle>, FolderWatchError>;
}

static BACKEND: RwLock<Option<Arc<dyn FolderWatchBackend>>> = RwLock::new(None);

/// The platform's folder watching from now on (none: there is none); this library's installer sets it as a platform
/// starts, a test may set its own.
pub fn set_folder_watch_backend(backend: Option<Arc<dyn FolderWatchBackend>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The platform's folder watching, if it set one.
pub fn folder_watch_backend() -> Option<Arc<dyn FolderWatchBackend>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

// ---- Bursts ----------------------------------------------------------------------------------------------------------

/// A burst's events put together: per path, what it comes to (created and changed: created; created and removed:
/// nothing; removed and created again: changed), in the order each path first came; renames and overflows as they
/// came (one overflow, at the end, for several).
pub fn coalesce(events: Vec<FolderEvent>) -> Vec<FolderEvent> {
    #[derive(Clone, Copy, PartialEq)]
    enum Net {
        Created,
        Removed,
        Modified,
        Gone,
    }
    let mut out: Vec<(Option<PathBuf>, Option<Net>, Option<FolderEvent>)> = Vec::new();
    let mut overflowed = false;
    for event in events {
        let (path, net) = match event {
            FolderEvent::Created(p) => (p, Net::Created),
            FolderEvent::Removed(p) => (p, Net::Removed),
            FolderEvent::Modified(p) => (p, Net::Modified),
            FolderEvent::Overflowed => {
                overflowed = true;
                continue;
            }
            renamed @ FolderEvent::Renamed { .. } => {
                out.push((None, None, Some(renamed)));
                continue;
            }
        };
        // (a rename since ends what came before it for its paths: they are new from there)
        let last_rename = out.iter().rposition(
            |(_, _, r)| matches!(r, Some(FolderEvent::Renamed { from, to }) if *from == path || *to == path),
        );
        let earlier = out
            .iter()
            .enumerate()
            .rposition(|(i, (p, _, _))| p.as_ref() == Some(&path) && last_rename.is_none_or(|r| i > r));
        match earlier {
            None => out.push((Some(path), Some(net), None)),
            Some(i) => {
                let before = out[i].1.unwrap_or(Net::Gone);
                out[i].1 = Some(match (before, net) {
                    (Net::Created, Net::Removed) | (Net::Gone, Net::Removed) => Net::Gone,
                    (Net::Created, _) | (Net::Gone, _) => Net::Created,
                    (Net::Removed, Net::Removed) | (Net::Modified, Net::Removed) => Net::Removed,
                    (Net::Removed, _) | (Net::Modified, _) => Net::Modified,
                });
            }
        }
    }
    let mut told: Vec<FolderEvent> = out
        .into_iter()
        .filter_map(|(path, net, renamed)| match (path, net) {
            (Some(p), Some(Net::Created)) => Some(FolderEvent::Created(p)),
            (Some(p), Some(Net::Removed)) => Some(FolderEvent::Removed(p)),
            (Some(p), Some(Net::Modified)) => Some(FolderEvent::Modified(p)),
            (Some(_), _) => None,
            (None, _) => renamed,
        })
        .collect();
    if overflowed {
        told.push(FolderEvent::Overflowed);
    }
    told
}

// ---- Watching --------------------------------------------------------------------------------------------------------

/// A folder watched from code (a view model's): `on_events` runs on the UI thread with each burst, until
/// [`stop`](Self::stop) or the watcher is dropped.
pub struct FolderWatcher {
    sink: FolderEventSink,
    handle: RefCell<Option<Box<dyn FolderWatchHandle>>>,
    scope: CoroutineScope,
}

impl FolderWatcher {
    /// Starts watching `folder` as `options` say, through the platform's backend, `on_events` run on this thread's
    /// main dispatcher (the UI thread's).
    ///
    /// Kotlin: `FolderWatcher(folder: String, options: FolderWatchOptions = FolderWatchOptions(), onEvents: (List<FolderEvent>) -> Unit)`
    pub fn start(
        folder: impl AsRef<Path>,
        options: FolderWatchOptions,
        on_events: impl Fn(Vec<FolderEvent>) + 'static,
    ) -> Result<FolderWatcher, FolderWatchError> {
        let backend = folder_watch_backend().ok_or(FolderWatchError::Unsupported)?;
        FolderWatcher::start_with(backend.as_ref(), folder.as_ref(), options, Rc::new(on_events))
    }

    /// The same, through `backend`.
    pub fn start_with(
        backend: &dyn FolderWatchBackend,
        folder: &Path,
        options: FolderWatchOptions,
        on_events: Rc<dyn Fn(Vec<FolderEvent>)>,
    ) -> Result<FolderWatcher, FolderWatchError> {
        let dispatcher = Dispatcher::try_main()
            .ok_or_else(|| FolderWatchError::Platform("no UI thread's dispatcher to tell the events on".into()))?;
        let sink = FolderEventSink::new();
        let handle = backend.watch(folder, options.recursive, sink.clone())?;
        let scope = CoroutineScope::new(&dispatcher);
        let s = sink.clone();
        scope.launch(async move {
            while s.ready().await {
                if options.debounce_ms > 0 {
                    // (quiet for a debounce, or four of them since the burst began)
                    let mut waited = 0;
                    loop {
                        let seen = s.count();
                        delay_ms(options.debounce_ms).await;
                        waited += 1;
                        if s.count() == seen || waited >= 4 {
                            break;
                        }
                    }
                }
                let events = coalesce(s.take());
                if !events.is_empty() && !s.is_stopped() {
                    on_events(events);
                }
            }
        });
        Ok(FolderWatcher { sink, handle: RefCell::new(Some(handle)), scope })
    }

    /// Stops watching: nothing more is told (a burst being put together is dropped).
    pub fn stop(&self) {
        self.sink.stop();
        self.handle.borrow_mut().take();
        self.scope.cancel();
    }
}

impl Drop for FolderWatcher {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Watches `path` while it is composed (the folders inside too if `recursive`), `on_events` (the latest given) run on
/// the UI thread with each burst of what happened in it; another `path` or `recursive` watches anew. A folder that
/// can't be watched is told to `on_error` (by default written to the log).
///
/// ```no_run
/// # use kompoz_folder_watch::{FolderWatchEffect, FolderEvent};
/// # use kompoz_runtime::kompozable;
/// #[kompozable]
/// fn Inbox(dir: String, seen: impl Fn(Vec<FolderEvent>) + 'static) {
///     kompoz_runtime::named_args!(FolderWatchEffect(dir, recursive = true, on_events = move |events| seen(events)));
/// }
/// ```
///
/// Kotlin: `FolderWatchEffect(path: String, recursive: Boolean = false, debounceMs: Long = 100, onError: (FolderWatchError) -> Unit = { }, onEvents: (List<FolderEvent>) -> Unit)`
#[kompozable]
pub fn FolderWatchEffect(
    path: impl Into<PathBuf>,
    #[default(false)] recursive: bool,
    #[default(100)] debounce_ms: u64,
    #[default(|e: FolderWatchError| eprintln!("kompoz: {e}"))] on_error: impl Fn(FolderWatchError) + 'static,
    on_events: impl Fn(Vec<FolderEvent>) + 'static,
) {
    let current: State<Rc<dyn Fn(Vec<FolderEvent>)>> =
        remember_updated_state!(Rc::new(on_events) as Rc<dyn Fn(Vec<FolderEvent>)>);
    let failed: State<Rc<dyn Fn(FolderWatchError)>> =
        remember_updated_state!(Rc::new(on_error) as Rc<dyn Fn(FolderWatchError)>);
    let key = (path.clone(), recursive, debounce_ms);
    DisposableEffect(key, move || {
        let options = FolderWatchOptions { recursive, debounce_ms };
        let watcher = FolderWatcher::start(&path, options, move |events| (current.get())(events));
        let watcher = Rc::new(RefCell::new(match watcher {
            Ok(w) => Some(w),
            Err(e) => {
                (failed.get())(e);
                None
            }
        }));
        on_dispose(move || drop(watcher.borrow_mut().take()))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A backend whose sinks the test tells events through.
    #[derive(Default)]
    struct Fake {
        sinks: Mutex<Vec<(PathBuf, bool, FolderEventSink)>>,
    }

    struct Handle;
    impl FolderWatchHandle for Handle {}

    impl FolderWatchBackend for Fake {
        fn watch(
            &self,
            folder: &Path,
            recursive: bool,
            sink: FolderEventSink,
        ) -> Result<Box<dyn FolderWatchHandle>, FolderWatchError> {
            if folder == Path::new("/missing") {
                return Err(FolderWatchError::NotFound(folder.into()));
            }
            self.sinks.lock().unwrap().push((folder.into(), recursive, sink));
            Ok(Box::new(Handle))
        }
    }

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    #[test]
    fn a_bursts_events_come_to_what_they_did() {
        use FolderEvent::*;
        let renamed = Renamed { from: p("/d/x"), to: p("/d/y") };
        let events = vec![
            Created(p("/d/a")),
            Modified(p("/d/a")),
            Modified(p("/d/b")),
            Created(p("/d/tmp")),
            Modified(p("/d/b")),
            Removed(p("/d/tmp")),
            Removed(p("/d/c")),
            Created(p("/d/c")),
            Overflowed,
            Modified(p("/d/x")),
            renamed.clone(),
            Modified(p("/d/y")),
            Overflowed,
        ];
        assert_eq!(
            coalesce(events),
            [
                Created(p("/d/a")),
                Modified(p("/d/b")),
                Modified(p("/d/c")),
                Modified(p("/d/x")),
                renamed,
                Modified(p("/d/y")),
                Overflowed
            ]
        );
    }

    #[test]
    fn a_watchers_bursts_are_told_on_the_ui_thread_after_they_settle() {
        let dispatcher = Dispatcher::new();
        dispatcher.make_main();
        let fake = Fake::default();
        let told: Rc<RefCell<Vec<Vec<FolderEvent>>>> = Rc::default();
        let t = told.clone();
        let options = FolderWatchOptions { recursive: true, debounce_ms: 100 };
        let watcher =
            FolderWatcher::start_with(&fake, Path::new("/d"), options, Rc::new(move |e| t.borrow_mut().push(e)))
                .expect("watched");
        let sink = fake.sinks.lock().unwrap()[0].2.clone();
        assert!(fake.sinks.lock().unwrap()[0].1, "recursive");
        let ms = 1_000_000;
        // (a thread of the backend's)
        let s = sink.clone();
        std::thread::spawn(move || {
            s.send(FolderEvent::Created(p("/d/a")));
            s.send(FolderEvent::Modified(p("/d/a")));
        })
        .join()
        .unwrap();
        dispatcher.run_timers(50 * ms);
        assert!(told.borrow().is_empty(), "not before the burst settles");
        sink.send(FolderEvent::Modified(p("/d/a")));
        dispatcher.run_timers(150 * ms);
        assert!(told.borrow().is_empty(), "still coming");
        dispatcher.run_timers(260 * ms);
        assert_eq!(*told.borrow(), [vec![FolderEvent::Created(p("/d/a"))]]);
        // A stream that never settles is told after four debounces.
        for i in 0..10 {
            sink.send(FolderEvent::Modified(p("/d/b")));
            dispatcher.run_timers((300 + i * 60) * ms);
        }
        assert_eq!(told.borrow().len(), 2, "{:?}", told.borrow());
        watcher.stop();
        sink.send(FolderEvent::Removed(p("/d/b")));
        assert!(sink.is_stopped());
        dispatcher.run_timers(2_000 * ms);
        assert_eq!(told.borrow().len(), 2, "nothing after it stopped");
        let missing = FolderWatcher::start_with(&fake, Path::new("/missing"), options, Rc::new(|_| {}));
        assert_eq!(missing.err(), Some(FolderWatchError::NotFound(p("/missing"))));
    }
}
