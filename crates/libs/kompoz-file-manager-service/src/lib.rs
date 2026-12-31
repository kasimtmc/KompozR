//! KompozR's file manager service, a KompozR library (stage 21; Raf's request): an app that serves
//! `org.freedesktop.FileManager1` on the session bus is the desktop's file manager — every app's "Show in folder"
//! (Firefox's downloads, an IDE's "reveal", KompozR's own `show_in_folder`) and the desktop's "Open containing folder"
//! come to it as a [`FileManagerRequest`]: the folders to show (`ShowFolders`), the files to show selected in theirs
//! (`ShowItems`), or the files whose properties to show (`ShowItemProperties`).
//!
//! ```text
//! FileManagerService(onRequest = { request ->
//!     when (request.kind) {
//!         FileManagerRequestKind.ShowFolders -> request.paths().forEach { openTab(it) }
//!         FileManagerRequestKind.ShowItems -> request.paths().forEach { openTab(it.parent, select = it) }
//!         FileManagerRequestKind.ShowItemProperties -> showProperties(request.paths())
//!     }
//! })
//! ```
//!
//! [`FileManagerService`] (a composable: served while it is composed, the requests given on the UI thread) or
//! [`serve_file_manager`] (served until its [`FileManagerServer`] is dropped, the requests given on its thread).
//!
//! How it fits the app's single instance: only the first launch serves (it owns the name; a later launch hands its
//! command line to the first and ends, kompoz-single-instance's way, before it composes anything). An app that
//! wants to be started by the desktop's request too installs a D-Bus service file ([`dbus_service_file`], under
//! [`service_file_name`]: `/usr/share/dbus-1/services/`; the manifest's `linux.dbus_services` key says so to the
//! kompoz tool's packages): the bus then starts the app when nobody owns the name, waits for it to own it, and hands
//! it the request it started it for. Several file managers each install their own file; the bus starts one of them.
//!
//! The name is asked for without a queue (a file manager running already keeps it: [`FileManagerServiceError::NameTaken`])
//! and may be taken by another that asks to replace it (the service then stops; `replace_existing` takes it from one
//! that allows it). Linux only ([`is_file_manager_service_available`]): Windows, macOS, Android and the web have no
//! such service.
//!
//! (stage 21) A KompozR library: the umbrella `kompoz` links it (`kompoz::file_manager_service`, feature
//! `file-manager-service`); an app on the crates directly names it once:
//! `kompoz_platform::link_libraries!(kompoz_file_manager_service);`.

#![deny(unsafe_code)]

#[cfg(target_os = "linux")]
pub mod linux;

// (Kotlin's toString() of its enums: `cargo xtask kotlin-index`'s)
mod kotlin_names;

use kompoz_runtime::{KotlinProperties, RememberObserver, SideEffect, kompozable, remember, remember_observer_keyed};
use std::cell::RefCell;
use std::fmt;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, RwLock};

// (stage 21) The library's installer: Linux's backend (the session bus) set as a desktop platform starts; none
// elsewhere, nor on the headless platform (a test sets its own).
fn start(start: &kompoz_platform_sys::library::Start) {
    #[cfg(target_os = "linux")]
    if matches!(
        start.platform,
        kompoz_platform_sys::library::PlatformKind::Wayland | kompoz_platform_sys::library::PlatformKind::X11
    ) {
        set_file_manager_service_backend(Some(Arc::new(linux::SessionBus::session())));
    }
    #[cfg(not(target_os = "linux"))]
    let _ = start;
}

kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-file-manager-service").on_start(start)
);

/// The well-known name served, and its object and interface.
pub const FILE_MANAGER_NAME: &str = "org.freedesktop.FileManager1";
pub const FILE_MANAGER_PATH: &str = "/org/freedesktop/FileManager1";
pub const FILE_MANAGER_INTERFACE: &str = "org.freedesktop.FileManager1";

/// What a request asks.
///
/// Kotlin: `FileManagerRequestKind`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FileManagerRequestKind {
    /// The folders shown (`ShowFolders`): each its own window or tab.
    ShowFolders,
    /// The files shown selected in their folders (`ShowItems`: "show in folder").
    ShowItems,
    /// The files' properties shown (`ShowItemProperties`).
    ShowItemProperties,
}

/// A request the desktop or another app made of the file manager.
#[derive(Clone, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct FileManagerRequest {
    pub kind: FileManagerRequestKind,
    /// The URIs it is about, as given (`file:///home/me/a.txt`; other schemes, `smb://…`, as a file manager may
    /// show them too).
    pub uris: Vec<String>,
    /// What lets the app take the focus for it (the caller's xdg-activation token or startup notification id, as a
    /// second instance's), none where the caller gave none.
    pub activation_token: Option<String>,
}

impl FileManagerRequest {
    /// The local files of its URIs (`file://` ones, percent-decoded), in their order; the others left out.
    pub fn paths(&self) -> Vec<PathBuf> {
        self.uris.iter().filter_map(|u| path_of_uri(u)).collect()
    }
}

/// A `file://` URI's path (percent-decoded; a host other than `localhost` or none isn't local: none).
pub fn path_of_uri(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let path = if rest.starts_with('/') { rest } else { rest.strip_prefix("localhost")? };
    if !path.starts_with('/') {
        return None;
    }
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && let (Some(Some(h)), Some(Some(l))) =
                (bytes.get(i + 1).map(|&b| hex(b)), bytes.get(i + 2).map(|&b| hex(b)))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        Some(PathBuf::from(std::ffi::OsString::from_vec(out)))
    }
    #[cfg(not(unix))]
    Some(PathBuf::from(String::from_utf8_lossy(&out).into_owned()))
}

/// Why the service couldn't be served.
///
/// Kotlin: `FileManagerServiceError`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum FileManagerServiceError {
    /// This platform has no such service (not Linux, or no session bus).
    Unsupported,
    /// Another file manager owns the name (and doesn't let it be taken, or `replace_existing` wasn't asked).
    NameTaken,
    /// What the bus said went wrong, in its words.
    Failed(String),
}

impl fmt::Display for FileManagerServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FileManagerServiceError::Unsupported => f.write_str("no file manager service on this platform"),
            FileManagerServiceError::NameTaken => write!(f, "another file manager serves {FILE_MANAGER_NAME}"),
            FileManagerServiceError::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for FileManagerServiceError {}

/// What hears the requests: called on the service's thread.
pub type FileManagerRequestHandler = Box<dyn Fn(FileManagerRequest) + Send + 'static>;

/// What a backend holds while it serves: dropped, the name is given back and the service ends.
pub trait ServedFileManager: Send {
    /// Whether it still owns the name (another file manager may have taken it).
    fn is_serving(&self) -> bool;
}

/// A platform's file manager service ([`set_file_manager_service_backend`]).
pub trait FileManagerServiceBackend: Send + Sync {
    /// Whether it can serve (asked on any thread, quickly).
    fn is_available(&self) -> bool;

    /// The service served until what this gives is dropped, each request given to `on_request` on a thread of its
    /// own; `replace_existing` as [`serve_file_manager`] says.
    fn serve(
        &self,
        replace_existing: bool,
        on_request: FileManagerRequestHandler,
    ) -> Result<Box<dyn ServedFileManager>, FileManagerServiceError>;
}

static BACKEND: RwLock<Option<Arc<dyn FileManagerServiceBackend>>> = RwLock::new(None);

/// The platform's file manager service from now on (set as it starts; a test's; none: there is none). A service
/// served goes on.
pub fn set_file_manager_service_backend(backend: Option<Arc<dyn FileManagerServiceBackend>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The platform's file manager service, if it has one.
pub fn file_manager_service_backend() -> Option<Arc<dyn FileManagerServiceBackend>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether this platform has the service (Linux's desktops, with a session bus): what an app shows its "Make this
/// the default file manager" by.
///
/// Kotlin: `isFileManagerServiceAvailable(): Boolean`
pub fn is_file_manager_service_available() -> bool {
    file_manager_service_backend().is_some_and(|b| b.is_available())
}

/// The service served ([`serve_file_manager`]): until it is dropped or [`stop`](Self::stop)ped, or another file
/// manager takes the name.
pub struct FileManagerServer {
    inner: Box<dyn ServedFileManager>,
}

impl FileManagerServer {
    /// Whether it still owns the name (another file manager may have taken it).
    pub fn is_serving(&self) -> bool {
        self.inner.is_serving()
    }

    /// The name given back, the service ended (as it is dropped).
    pub fn stop(self) {}
}

impl fmt::Debug for FileManagerServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FileManagerServer").field("serving", &self.is_serving()).finish()
    }
}

/// Serves `org.freedesktop.FileManager1` on the session bus until what this gives is dropped: each request given to
/// `on_request` on the service's own thread (answered to its caller first: a caller never waits for the app).
/// `replace_existing` takes the name from a file manager that owns it and allows that; without it a name owned is
/// [`FileManagerServiceError::NameTaken`].
///
/// Kotlin: `serveFileManager(replaceExisting: Boolean, onRequest: (FileManagerRequest) -> Unit): Result<FileManagerServer>`
pub fn serve_file_manager(
    replace_existing: bool,
    on_request: impl Fn(FileManagerRequest) + Send + 'static,
) -> Result<FileManagerServer, FileManagerServiceError> {
    let backend =
        file_manager_service_backend().filter(|b| b.is_available()).ok_or(FileManagerServiceError::Unsupported)?;
    backend.serve(replace_existing, Box::new(on_request)).map(|inner| FileManagerServer { inner })
}

/// What carries the requests to the UI thread, and the server (dropped as the composable leaves).
struct ComposedServer {
    server: RefCell<Option<FileManagerServer>>,
}

impl RememberObserver for ComposedServer {
    fn on_forgotten(&self) {
        self.server.borrow_mut().take();
    }
    fn on_abandoned(&self) {
        self.on_forgotten();
    }
}

/// The app is the desktop's file manager while this is composed (and `enabled`): `org.freedesktop.FileManager1`
/// served ([`serve_file_manager`]), each request given to `on_request` on the UI thread (the latest `on_request`
/// given). Composed at the app's root, it serves as long as the app runs; where the name can't be had (another file
/// manager keeps it, not Linux) it says why in the log and serves nothing.
#[kompozable]
pub fn FileManagerService(
    #[default(true)] enabled: bool,
    #[default(false)] replace_existing: bool,
    on_request: impl Fn(FileManagerRequest) + 'static,
) {
    let current: Rc<RefCell<Rc<dyn Fn(FileManagerRequest)>>> =
        remember(|| Rc::new(RefCell::new(Rc::new(|_| {}) as Rc<dyn Fn(FileManagerRequest)>)));
    let c = current.clone();
    let handler: Rc<dyn Fn(FileManagerRequest)> = Rc::new(on_request);
    SideEffect(move || *c.borrow_mut() = handler.clone());
    let channel = remember(kompoz_coroutines::Channel::<FileManagerRequest>::unlimited);
    let to = channel.clone();
    remember_observer_keyed((enabled, replace_existing), move || {
        let server = enabled
            .then(|| {
                let to = to.clone();
                serve_file_manager(replace_existing, move |r| {
                    let _ = to.try_send(r);
                })
            })
            .and_then(|served| {
                served.map_err(|e| kompoz_platform_sys::system::log(&format!("kompoz: file manager service: {e}"))).ok()
            });
        ComposedServer { server: RefCell::new(server) }
    });
    kompoz_coroutines::LaunchedEffect((), async move {
        while let Some(request) = channel.receive().await {
            let f = current.borrow().clone();
            f(request);
        }
    });
}

/// The name of the D-Bus service file an app installs for the name (`<app id>.FileManager1.service`: its own, beside
/// other file managers').
pub fn service_file_name(app_id: &str) -> String {
    format!("{app_id}.FileManager1.service")
}

/// The D-Bus service file that has the bus start the app (`exec`: its program and arguments, as `Exec=` takes them)
/// when a request comes and nobody owns the name.
pub fn dbus_service_file(exec: &str) -> String {
    format!("[D-BUS Service]\nName={FILE_MANAGER_NAME}\nExec={exec}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_uris_become_paths() {
        assert_eq!(path_of_uri("file:///home/me/My%20Files/a%23.txt"), Some(PathBuf::from("/home/me/My Files/a#.txt")));
        assert_eq!(path_of_uri("file://localhost/tmp/x"), Some(PathBuf::from("/tmp/x")));
        assert_eq!(path_of_uri("file:///tmp/%C3%BC%2"), Some(PathBuf::from("/tmp/ü%2")));
        assert_eq!(path_of_uri("file://server/share/x"), None);
        assert_eq!(path_of_uri("smb://server/share"), None);
        let request = FileManagerRequest {
            kind: FileManagerRequestKind::ShowItems,
            uris: vec!["file:///a".into(), "sftp://h/b".into(), "file:///c%20d".into()],
            activation_token: None,
        };
        assert_eq!(request.paths(), [PathBuf::from("/a"), PathBuf::from("/c d")]);
    }

    #[test]
    fn the_service_file_names_the_app() {
        assert_eq!(service_file_name("com.plyg.raf"), "com.plyg.raf.FileManager1.service");
        assert_eq!(
            dbus_service_file("/usr/bin/raf --file-manager"),
            "[D-BUS Service]\nName=org.freedesktop.FileManager1\nExec=/usr/bin/raf --file-manager\n"
        );
    }
}
