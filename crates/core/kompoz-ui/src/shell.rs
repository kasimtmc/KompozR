//! (stage 19) The desktop's file manager and the system's handlers, with their answer: a file shown in its folder,
//! selected ("Show in folder"), and a link or a file opened by the app the system has for it — told whether it
//! was ([`LocalUriHandler`](crate::platform::LocalUriHandler)'s `open_uri` tells nothing).
//!
//! ```text
//! scope.launch {
//!     showInFolder(listOf(photo)).onFailure { snackbar.show("Can't show it: $it") }
//!     when (val r = openUriForResult("https://example.org")) { … }
//! }
//! ```
//!
//! Each platform as it does it ([`ShellBackend`], set as the platform starts): Linux asks the file manager over D-Bus
//! (`org.freedesktop.FileManager1.ShowItems`: Dolphin, Nautilus, Nemo, Thunar, Caja, PCManFM…), else opens the
//! folder (`xdg-open`: unselected); it opens links and files with `xdg-open` (the desktop portal's, inside a
//! Flatpak), its exit telling whether something opened it. Windows: `SHOpenFolderAndSelectItems` and
//! `ShellExecuteExW`. macOS: `NSWorkspace`'s `activateFileViewerSelectingURLs` and `openURL`. Android opens links and
//! files with an intent (no app for it: [`ShellError::NoHandler`]); it has no folder to show a file in (its file
//! managers take no selection): [`ShellError::Unsupported`]. The web opens a link in a new tab (refused by the
//! browser's popup blocker: [`ShellError::Failed`]) and has no folders. See docs/limits.md.
//!
//! (stage 20) Another installed app opened by its package name, as the launcher opens it ([`open_app`]): Android's
//! alone (`PackageManager.getLaunchIntentForPackage`, then `startActivity` in a new task); the other platforms answer
//! [`OpenAppResult::Unsupported`].

use std::cell::RefCell;
use std::fmt;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

/// Why a file couldn't be shown or a link opened.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ShellError {
    /// The platform can't do it (the web's folders, Android's file managers), or no backend was set.
    Unsupported,
    /// The file to show isn't there.
    NotFound(PathBuf),
    /// No app opens it (no browser, no app for the file's type or the link's scheme), in the system's words.
    NoHandler(String),
    /// What the system said went wrong otherwise, in its words.
    Failed(String),
}

impl fmt::Display for ShellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShellError::Unsupported => f.write_str("not possible on this platform"),
            ShellError::NotFound(p) => write!(f, "{} isn't there", p.display()),
            ShellError::NoHandler(why) => write!(f, "no app opens it: {why}"),
            ShellError::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for ShellError {}

struct Slot {
    result: Option<Result<(), ShellError>>,
    waker: Option<Waker>,
}

/// Where a backend gives its answer, once, from any thread.
pub struct ShellAnswer(Arc<Mutex<Slot>>);

impl ShellAnswer {
    /// An answer read back by [`try_take`](Self::try_take) (a backend's tests).
    pub fn detached() -> (ShellAnswer, ShellAnswerReader) {
        let slot = Arc::new(Mutex::new(Slot { result: None, waker: None }));
        (ShellAnswer(slot.clone()), ShellAnswerReader(slot))
    }

    /// The answer: done (`Ok`), or why not.
    pub fn give(self, result: Result<(), ShellError>) {
        let waker = {
            let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
            s.result = Some(result);
            s.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    }
}

/// The waiting side of a [`ShellAnswer`]: a future of its result.
pub struct ShellAnswerReader(Arc<Mutex<Slot>>);

impl ShellAnswerReader {
    /// The answer, if it came.
    pub fn try_take(&self) -> Option<Result<(), ShellError>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).result.take()
    }
}

impl Future for ShellAnswerReader {
    type Output = Result<(), ShellError>;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match s.result.take() {
            Some(r) => Poll::Ready(r),
            None => {
                s.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

/// A platform's file manager and handlers ([`set_shell_backend`]): called on the UI thread, answering when it knows
/// (at once, or from a thread of its own: never blocking the UI thread on another app).
pub trait ShellBackend {
    /// `paths` (there, absolute) shown in the file manager, selected (several: in one window where it can).
    fn show_in_folder(&self, paths: &[PathBuf], answer: ShellAnswer);

    /// `uri` (a link, a `file:` URI or a path) opened by what the system has for it.
    fn open(&self, uri: &str, answer: ShellAnswer);

    /// (stage 20) The installed app of `package_name` (a valid package name) opened as the launcher opens it, at
    /// once; a platform without installed apps by package name answers [`OpenAppResult::Unsupported`] (the default).
    fn open_app(&self, package_name: &str) -> OpenAppResult {
        let _ = package_name;
        OpenAppResult::Unsupported
    }
}

kompoz_runtime::tls::thread_local! {
    static BACKEND: RefCell<Option<Rc<dyn ShellBackend>>> = const { RefCell::new(None) };
}

/// The platform's file manager and handlers from now on, on the UI thread (none: there are none); the platform sets
/// them as it starts, a test may set its own.
pub fn set_shell_backend(backend: Option<Rc<dyn ShellBackend>>) {
    BACKEND.with(|b| *b.borrow_mut() = backend);
}

fn backend() -> Option<Rc<dyn ShellBackend>> {
    BACKEND.with(|b| b.borrow().clone())
}

/// Shows `paths` in the desktop's file manager, selected — what "Show in folder" does (module docs); suspends until
/// the file manager was asked. Paths are made absolute; one that isn't there is [`ShellError::NotFound`].
///
/// Kotlin: `showInFolder(paths: List<String>): Result<Unit>`
pub async fn show_in_folder<P: Into<PathBuf>>(paths: impl IntoIterator<Item = P>) -> Result<(), ShellError> {
    let mut absolute = Vec::new();
    for p in paths {
        let p: PathBuf = p.into();
        let full = std::path::absolute(&p).unwrap_or(p);
        if !full.exists() {
            return Err(ShellError::NotFound(full));
        }
        absolute.push(full);
    }
    if absolute.is_empty() {
        return Ok(());
    }
    let Some(b) = backend() else { return Err(ShellError::Unsupported) };
    let (answer, reader) = ShellAnswer::detached();
    b.show_in_folder(&absolute, answer);
    reader.await
}

/// Opens `uri` (a link, a `file:` URI or a file's path) with what the system has for it, as `LocalUriHandler`'s
/// `open_uri` does — told whether it could (module docs).
///
/// Kotlin: `openUriForResult(uri: String): Result<Unit>`
pub async fn open_uri_for_result(uri: impl Into<String>) -> Result<(), ShellError> {
    let uri = uri.into();
    let Some(b) = backend() else { return Err(ShellError::Unsupported) };
    let (answer, reader) = ShellAnswer::detached();
    b.open(&uri, answer);
    reader.await
}

/// (stage 20) What [`open_app`] did.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum OpenAppResult {
    /// The app's launcher activity was started: the app is brought to the front (its task as it is, where it is
    /// running).
    Opened,
    /// No app of that package to open: it isn't installed, this app can't see it (Android 11+'s package visibility:
    /// the package isn't among the app's `android.queries.packages` of `[package.metadata.kompoz]`), or it has no
    /// launcher activity.
    NotFound,
    /// The platform has no installed apps to open by package name (every platform but Android), or no backend was
    /// set.
    Unsupported,
    /// The name isn't a package name, or the system refused (a `SecurityException` …), in its words.
    Failed(String),
}

impl fmt::Display for OpenAppResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpenAppResult::Opened => f.write_str("opened"),
            OpenAppResult::NotFound => {
                f.write_str("no such app to open (not installed, not visible to this app, or no launcher activity)")
            }
            OpenAppResult::Unsupported => f.write_str("not possible on this platform"),
            OpenAppResult::Failed(why) => f.write_str(why),
        }
    }
}

/// Whether `name` is a package name as Android takes one (`com.example.app`): two parts or more split by `.`, each a
/// letter, then letters, digits and `_`.
fn is_package_name(name: &str) -> bool {
    let part = |p: &str| {
        p.starts_with(|c: char| c.is_ascii_alphabetic()) && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    name.contains('.') && name.split('.').all(part)
}

/// (stage 20) Opens the installed app of `package_name` the way the launcher does: its launch intent
/// (`context.packageManager.getLaunchIntentForPackage(packageName)`) started in a new task
/// (`FLAG_ACTIVITY_NEW_TASK`, no extras), so a running app comes to the front as it is. Android's alone: every other
/// platform answers [`OpenAppResult::Unsupported`]. Android 11 and later show an app only the packages it declares
/// (its manifest's `<queries>`): name each package the app opens in `[package.metadata.kompoz.android.queries]`'s
/// `packages` (docs/reference/en/manifest.md); one it doesn't name is [`OpenAppResult::NotFound`], as one that isn't
/// installed. Called on the UI thread (a click's handler, an effect); it answers at once. A name that isn't a
/// package name is [`OpenAppResult::Failed`] on every platform.
///
/// ```text
/// when (openApp("com.example.gallery")) {
///     OpenAppResult.Opened -> {}
///     OpenAppResult.NotFound -> snackbar.show("Install the gallery first")
///     else -> {}
/// }
/// ```
///
/// Kotlin: `openApp(packageName: String): OpenAppResult`
pub fn open_app(package_name: impl AsRef<str>) -> OpenAppResult {
    let package_name = package_name.as_ref();
    if !is_package_name(package_name) {
        return OpenAppResult::Failed(format!("{package_name:?} isn't a package name (com.example.app)"));
    }
    match backend() {
        Some(b) => b.open_app(package_name),
        None => OpenAppResult::Unsupported,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        asked: RefCell<Vec<String>>,
    }

    impl ShellBackend for Fake {
        fn show_in_folder(&self, paths: &[PathBuf], answer: ShellAnswer) {
            self.asked.borrow_mut().push(format!("show {}", paths.len()));
            std::thread::spawn(move || answer.give(Ok(())));
        }
        fn open(&self, uri: &str, answer: ShellAnswer) {
            self.asked.borrow_mut().push(format!("open {uri}"));
            answer.give(if uri.starts_with("nope:") { Err(ShellError::NoHandler(uri.into())) } else { Ok(()) });
        }
    }

    fn block_on<T>(f: impl Future<Output = T>) -> T {
        let mut f = std::pin::pin!(f);
        let mut cx = Context::from_waker(Waker::noop());
        for _ in 0..1000 {
            if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
                return v;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("no answer");
    }

    #[test]
    fn the_shells_answers_come_back() {
        set_shell_backend(None);
        assert_eq!(block_on(open_uri_for_result("https://example.org")), Err(ShellError::Unsupported));
        let fake = Rc::new(Fake::default());
        set_shell_backend(Some(fake.clone()));
        let here = std::env::current_dir().unwrap();
        assert_eq!(block_on(show_in_folder(vec![PathBuf::from("Cargo.toml")])), Ok(()));
        let missing = here.join("no-such-file");
        assert_eq!(block_on(show_in_folder(vec![missing.clone()])), Err(ShellError::NotFound(missing)));
        assert_eq!(block_on(open_uri_for_result("nope:x")), Err(ShellError::NoHandler("nope:x".into())));
        assert_eq!(block_on(open_uri_for_result("https://example.org")), Ok(()));
        assert_eq!(*fake.asked.borrow(), ["show 1", "open nope:x", "open https://example.org"]);
        set_shell_backend(None);
    }

    /// Android's apps, as its backend answers: one installed, one refused, the others not there.
    struct Apps;

    impl ShellBackend for Apps {
        fn show_in_folder(&self, _: &[PathBuf], answer: ShellAnswer) {
            answer.give(Err(ShellError::Unsupported));
        }
        fn open(&self, _: &str, answer: ShellAnswer) {
            answer.give(Err(ShellError::Unsupported));
        }
        fn open_app(&self, package_name: &str) -> OpenAppResult {
            match package_name {
                "com.example.gallery" => OpenAppResult::Opened,
                "com.example.locked" => OpenAppResult::Failed("SecurityException: not exported".into()),
                _ => OpenAppResult::NotFound,
            }
        }
    }

    #[test]
    fn an_app_is_opened_by_its_package_name() {
        // No backend, and a platform's that has no apps by package name (the desktop's, the web's): unsupported.
        set_shell_backend(None);
        assert_eq!(open_app("com.example.gallery"), OpenAppResult::Unsupported);
        set_shell_backend(Some(Rc::new(Fake::default())));
        assert_eq!(open_app("com.example.gallery"), OpenAppResult::Unsupported);
        // Android's answers, as its backend gives them.
        set_shell_backend(Some(Rc::new(Apps)));
        assert_eq!(open_app("com.example.gallery"), OpenAppResult::Opened);
        assert_eq!(open_app(String::from("com.example.missing")), OpenAppResult::NotFound);
        assert_eq!(open_app("com.example.locked"), OpenAppResult::Failed("SecurityException: not exported".into()));
        // A name that isn't a package's never reaches the platform, on any of them.
        for bad in ["", "gallery", "com..gallery", ".com.gallery", "com.gallery.", "com.1gallery", "com.gal lery"] {
            match open_app(bad) {
                OpenAppResult::Failed(why) => assert!(why.contains("isn't a package name"), "{bad}: {why}"),
                other => panic!("{bad}: {other:?}"),
            }
        }
        set_shell_backend(None);
        assert!(matches!(open_app("gallery"), OpenAppResult::Failed(_)));
        assert_eq!(OpenAppResult::Unsupported.to_string(), "not possible on this platform");
    }

    #[test]
    fn package_names_are_androids() {
        for ok in ["com.plyg.sergi", "com.android.settings", "a.b", "dev.kompozr.showcase_2", "Com.Example.App"] {
            assert!(is_package_name(ok), "{ok}");
        }
        for bad in ["", "sergi", "com.", ".com", "com..x", "com.2x", "com._x", "com.x-y", "com.x.ş", "com.x y"] {
            assert!(!is_package_name(bad), "{bad}");
        }
    }
}
