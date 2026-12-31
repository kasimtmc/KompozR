//! KompozR's privileged helper, a KompozR library (stage 21): one small program of the app's own, installed with its
//! package, run as the administrator — what a file manager needs to change a file the user doesn't own, a disk tool
//! to format a disk — with the desktop's own prompt asking the user first, and polkit asked beforehand whether the
//! user may ([`check_privileged_authorization`]): the same API on every platform, with a query of what this platform
//! can do ([`is_privileged_available`]).
//!
//! ```text
//! scope.launch {
//!     if (isPrivilegedAvailable(PrivilegedFeature.RunHelper)) {
//!         runPrivilegedHelper("chown-helper", listOf("1000:1000", path)).onSuccess { out ->
//!             if (out.exitCode != 0) status = out.stderr.decodeToString()
//!         }.onFailure { status = "$it" }                  // PrivilegedError.NotAuthorized: the user said no
//!     }
//! }
//! ```
//!
//! - **Linux**: polkit ([`polkit`]). The helper runs through `pkexec` (the system's, never one of the user's `PATH`),
//!   which takes the app's own action for it — the policy file its package installs in
//!   `/usr/share/polkit-1/actions`, whose `org.freedesktop.policykit.exec.path` is the helper's path — and asks the
//!   user in the desktop's authentication agent with the action's message (an administrator's password, kept a
//!   while where the action says `auth_admin_keep`). The app's manifest names each helper
//!   (`[[package.metadata.kompoz.linux.privileged_helpers]]`: its program's `name`, the prompt's `message`, who may:
//!   `allow`); its package installs the program at `<prefix>/libexec/<app id>/<name>` (Arch's `<prefix>/lib/<app
//!   id>/<name>`: [`helper_path`]) and the action
//!   `<app id>.<name>` ([`helper_action_id`]) beside it (kompoz-api-index's `App::polkit_policy`). The authorization
//!   is asked of polkit's authority on the system bus (`CheckAuthorization`, the app's connection the subject).
//!   Inside a sandbox (Flatpak, Snap) nothing runs as the administrator: not available.
//! - Windows, macOS, Android, the web and the headless platform: none ([`PrivilegedError::Unsupported`]). (Windows'
//!   elevation is UAC's, an app's own manifest's; the updater has its own.)
//!
//! The functions suspend: each runs on a thread of its own (the prompt stays up as long as the user takes; the helper
//! as long as it works). A helper is given its arguments (no shell) and its input, and runs with pkexec's clean
//! environment; what it writes comes back whole ([`HelperOutput`]). See docs/limits.md.
//!
//! (stage 21) A KompozR library: the umbrella `kompoz` links it (`kompoz::privileged`, feature `privileged`); an app
//! on the crates directly names it once: `kompoz_platform::link_libraries!(kompoz_privileged);`.

#![deny(unsafe_code)]

#[cfg(target_os = "linux")]
pub mod polkit;

// (Kotlin's toString() of its enums: `cargo xtask kotlin-index`'s)
mod kotlin_names;

use kompoz_runtime::KotlinProperties;
use std::fmt;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex, RwLock};
use std::task::{Context, Poll, Waker};

// (stage 21) The library's installer: polkit's backend set as a Linux platform starts (none in a sandbox).
fn start(start: &kompoz_platform_sys::library::Start) {
    #[cfg(target_os = "linux")]
    if matches!(
        start.platform,
        kompoz_platform_sys::library::PlatformKind::Wayland | kompoz_platform_sys::library::PlatformKind::X11
    ) && let Some(polkit) = polkit::Polkit::system()
    {
        set_privileged_backend(Some(Arc::new(polkit)));
    }
    #[cfg(not(target_os = "linux"))]
    let _ = start;
}

kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-privileged").on_start(start));

/// What [`is_privileged_available`] is asked about.
///
/// Kotlin: `PrivilegedFeature`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PrivilegedFeature {
    /// A helper run as the administrator: [`run_privileged_helper`], [`run_privileged`].
    RunHelper,
    /// The system asked whether the user may do an action: [`check_privileged_authorization`].
    CheckAuthorization,
}

/// What polkit says of an action for this app's user.
///
/// Kotlin: `Authorization`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Authorization {
    /// Allowed (without asking, or the user just proved it is them).
    Authorized,
    /// Allowed once the user authenticates (asked without the prompt: it would ask).
    AuthenticationRequired,
    /// Not allowed (or the user dismissed the prompt).
    NotAuthorized,
}

/// What a helper did: its exit code and what it wrote.
#[derive(Clone, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct HelperOutput {
    /// Its exit code (0: done; -1 where a signal ended it).
    pub exit_code: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// Why it couldn't be done.
///
/// Kotlin: `PrivilegedError`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum PrivilegedError {
    /// This platform can't do it ([`is_privileged_available`] says so), or no backend was set.
    Unsupported,
    /// The helper isn't installed there (a build run from its folder, a package without it).
    NotFound(PathBuf),
    /// The user didn't authenticate (dismissed the prompt, failed it) or isn't allowed.
    NotAuthorized,
    /// No authentication agent could ask the user (a session without one, polkit not running).
    NoAgent,
    /// What the system said went wrong otherwise, in its words.
    Failed(String),
}

impl fmt::Display for PrivilegedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PrivilegedError::Unsupported => f.write_str("nothing runs as the administrator on this platform"),
            PrivilegedError::NotFound(p) => write!(f, "{} isn't installed", p.display()),
            PrivilegedError::NotAuthorized => f.write_str("not authorized"),
            PrivilegedError::NoAgent => f.write_str("no authentication agent to ask the user"),
            PrivilegedError::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for PrivilegedError {}

/// A platform's privileged runs ([`set_privileged_backend`]): each call made on a thread of [`kompoz_privileged`]'s
/// own (blocking it as long as the prompt and the helper take), never on the UI thread.
///
/// [`kompoz_privileged`]: crate
pub trait PrivilegedBackend: Send + Sync {
    /// Whether it can do `feature` (asked on any thread, quickly).
    fn is_available(&self, feature: PrivilegedFeature) -> bool;

    /// `program` (absolute, there) run as the administrator with `args`, `input` its standard input.
    fn run(&self, program: &Path, args: &[String], input: &[u8]) -> Result<HelperOutput, PrivilegedError>;

    /// Whether the user may do the action `action_id`; with `interactive` the user is asked where it takes that
    /// (the prompt's answer then), else only what it would take is said.
    fn check(&self, action_id: &str, interactive: bool) -> Result<Authorization, PrivilegedError>;
}

static BACKEND: RwLock<Option<Arc<dyn PrivilegedBackend>>> = RwLock::new(None);

/// The platform's privileged runs from now on (set as it starts; a test's; none: there are none).
pub fn set_privileged_backend(backend: Option<Arc<dyn PrivilegedBackend>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The platform's privileged runs, if it has them.
pub fn privileged_backend() -> Option<Arc<dyn PrivilegedBackend>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether this platform can do `feature` (module docs): what an app shows its "as administrator" items by.
///
/// Kotlin: `isPrivilegedAvailable(feature: PrivilegedFeature): Boolean`
pub fn is_privileged_available(feature: PrivilegedFeature) -> bool {
    privileged_backend().is_some_and(|b| b.is_available(feature))
}

/// The polkit action of the app's helper `name`: `<app id>.<name>` (lower case, `_` as `-`: polkit's ids), what its
/// package's policy file declares.
///
/// Kotlin: `helperActionId(name: String): String`
pub fn helper_action_id(name: &str) -> String {
    let id = kompoz_platform_sys::system::app_id();
    format!("{}.{}", id.to_ascii_lowercase().replace('_', "-"), name.to_ascii_lowercase().replace('_', "-"))
}

/// Where the app's package installed its helper `name`: `<prefix>/libexec/<app id>/<name>` (on Arch Linux, which has
/// no libexec, `<prefix>/lib/<app id>/<name>`: the one of the two that is there), the prefix the app's own
/// program's — `<prefix>/bin/<program>` (`/usr/bin/raf` → `/usr/libexec/com.plyg.raf/<name>`) or, as the kompoz
/// tool's packages install it, `<prefix>/lib/<package>/<program>` (`/usr/lib/raf/raf`, its `bin/raf` a link to it);
/// none where the program is in neither (a build folder's).
///
/// Kotlin: `helperPath(name: String): String?`
pub fn helper_path(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    helper_path_of(&exe, &kompoz_platform_sys::system::app_id(), name)
}

/// [`helper_path`] of the program `exe` of the app `id`.
fn helper_path_of(exe: &Path, id: &str, name: &str) -> Option<PathBuf> {
    let dir = exe.parent()?;
    let prefix = if dir.file_name()? == "bin" {
        dir.parent().unwrap_or(Path::new("/"))
    } else {
        let lib = dir.parent()?;
        if lib.file_name()? != "lib" {
            return None;
        }
        lib.parent().unwrap_or(Path::new("/"))
    };
    let libexec = prefix.join("libexec").join(id).join(name);
    let lib = prefix.join("lib").join(id).join(name);
    Some(if !libexec.exists() && lib.exists() { lib } else { libexec })
}

// ---- The calls, each on a thread of its own ----------------------------------------------------------------------

struct Slot<T> {
    value: Option<T>,
    waker: Option<Waker>,
}

/// The answer of a call made on a thread of its own: a future of it.
struct Answer<T>(Arc<Mutex<Slot<T>>>);

impl<T> Future for Answer<T> {
    type Output = T;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match s.value.take() {
            Some(v) => Poll::Ready(v),
            None => {
                s.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

/// `work` done with the backend on a thread of its own; [`PrivilegedError::Unsupported`] without one.
async fn on_thread<T: Send + 'static>(
    work: impl FnOnce(&dyn PrivilegedBackend) -> Result<T, PrivilegedError> + Send + 'static,
) -> Result<T, PrivilegedError> {
    let Some(backend) = privileged_backend() else { return Err(PrivilegedError::Unsupported) };
    let slot = Arc::new(Mutex::new(Slot { value: None, waker: None }));
    let theirs = slot.clone();
    let spawned = std::thread::Builder::new().name("kompoz-privileged".into()).spawn(move || {
        let value = work(&*backend);
        let waker = {
            let mut s = theirs.lock().unwrap_or_else(|e| e.into_inner());
            s.value = Some(value);
            s.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    });
    if let Err(e) = spawned {
        return Err(PrivilegedError::Failed(format!("no thread to work on: {e}")));
    }
    Answer(slot).await
}

/// Runs the app's helper `name` (installed with its package: [`helper_path`]) as the administrator with `args` and
/// `input` as its standard input, the desktop's prompt asking the user first; suspends until it ended. Its output,
/// whatever its exit code; [`PrivilegedError::NotAuthorized`] where the user said no, [`PrivilegedError::NotFound`]
/// where it isn't installed.
///
/// Kotlin: `runPrivilegedHelper(name: String, args: List<String>, input: ByteArray): Result<HelperOutput>`
pub async fn run_privileged_helper(
    name: &str,
    args: Vec<String>,
    input: Vec<u8>,
) -> Result<HelperOutput, PrivilegedError> {
    if privileged_backend().is_none() {
        return Err(PrivilegedError::Unsupported);
    }
    let program = helper_path(name).ok_or_else(|| PrivilegedError::NotFound(PathBuf::from(name)))?;
    run_privileged(program, args, input).await
}

/// Runs `program` (an absolute path; an action of the app's names it) as the administrator, as
/// [`run_privileged_helper`] does.
///
/// Kotlin: `runPrivileged(program: String, args: List<String>, input: ByteArray): Result<HelperOutput>`
pub async fn run_privileged(
    program: impl Into<PathBuf>,
    args: Vec<String>,
    input: Vec<u8>,
) -> Result<HelperOutput, PrivilegedError> {
    let program: PathBuf = program.into();
    if privileged_backend().is_none() {
        return Err(PrivilegedError::Unsupported);
    }
    if !program.is_absolute() || !program.is_file() {
        return Err(PrivilegedError::NotFound(program));
    }
    on_thread(move |b| b.run(&program, &args, &input)).await
}

/// Whether the user may do the action `action_id` (the app's helper's: [`helper_action_id`]); with `interactive` the
/// desktop's prompt asks the user where it takes that, the answer the prompt's; without, only what it would take.
///
/// Kotlin: `checkPrivilegedAuthorization(actionId: String, interactive: Boolean): Result<Authorization>`
pub async fn check_privileged_authorization(
    action_id: &str,
    interactive: bool,
) -> Result<Authorization, PrivilegedError> {
    let action = action_id.to_string();
    on_thread(move |b| b.check(&action, interactive)).await
}

#[cfg(test)]
mod tests {
    use super::helper_path_of;
    use std::path::{Path, PathBuf};

    /// A helper is found at its prefix's libexec (Arch's lib where only it has it), the program at `bin/` or in
    /// the kompoz tool's `lib/<package>/`; a program elsewhere (a build folder's) has none.
    #[test]
    fn a_helper_is_at_the_programs_prefix() {
        let id = "com.plyg.raf";
        let at = |exe: &str| helper_path_of(Path::new(exe), id, "chown-helper");
        let libexec = Some(PathBuf::from("/usr/libexec/com.plyg.raf/chown-helper"));
        assert_eq!(at("/usr/bin/raf"), libexec);
        assert_eq!(at("/usr/lib/raf/raf"), libexec);
        assert_eq!(at("/opt/x/bin/raf"), Some(PathBuf::from("/opt/x/libexec/com.plyg.raf/chown-helper")));
        assert_eq!(at("/home/u/raf/target/debug/raf"), None);
        assert_eq!(at("raf"), None);
        // (only Arch's place there: that one)
        let prefix = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../target/tmp")
            .join(format!("kompoz-privileged-helper-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&prefix);
        let arch = prefix.join("lib").join(id).join("chown-helper");
        std::fs::create_dir_all(arch.parent().unwrap()).unwrap();
        std::fs::write(&arch, b"").unwrap();
        let exe = prefix.join("lib/raf/raf");
        assert_eq!(helper_path_of(&exe, id, "chown-helper"), Some(arch));
        let libexec = prefix.join("libexec").join(id).join("chown-helper");
        std::fs::create_dir_all(libexec.parent().unwrap()).unwrap();
        std::fs::write(&libexec, b"").unwrap();
        assert_eq!(helper_path_of(&exe, id, "chown-helper"), Some(libexec));
        let _ = std::fs::remove_dir_all(&prefix);
    }
}
