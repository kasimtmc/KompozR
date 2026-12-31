//! KompozR's package installer, a KompozR library (stage 21): an APK installed through Android's PackageInstaller —
//! "install unknown apps" asked for first where the user hasn't allowed the app it, the system's confirmation shown
//! where it asks for one, its statuses the install's states and errors —, the same API on every platform, with a
//! query of whether this platform can ([`is_package_installer_available`]). The updater installs the app's own
//! update with it; kompoz-apk's `install_apk` any APK.
//!
//! ```text
//! scope.launch {
//!     installPackage(apkPath, InstallOptions()) { state -> status = "$state" }
//!         .onSuccess { status = "installed" }
//!         .onFailure { status = "$it" }                   // InstallError.NotAuthorized: "install unknown apps" refused
//! }
//! ```
//!
//! - **Android** (`KompozPackageInstaller`, a Kotlin object of the library's `android/` module): "install unknown
//!   apps" not allowed (`canRequestPackageInstalls()` false) — the system's page for the app opened
//!   (`ACTION_MANAGE_UNKNOWN_APP_SOURCES`), the state [`InstallState::RequiresPermission`], looked at again as the
//!   app's activity resumes; then a session (`MODE_FULL_INSTALL`, `INSTALL_REASON_USER`, the package name where the
//!   options give one, on Android 12+ no confirmation asked where [`InstallOptions::require_user_action`] is false and
//!   the app is the package's installer of record), the APK streamed into it on a thread of its own, committed with
//!   an explicit broadcast to its receiver; the system's confirmation ([`InstallState::PendingUserAction`]) started
//!   over the app's activity. The module's manifest declares `REQUEST_INSTALL_PACKAGES` and the receiver: an app
//!   carries them only when it has this library (Google Play restricts the permission: a store flavor leaves out the
//!   libraries that need it).
//! - Linux, Windows, macOS, the web and the headless platform install no APK: [`InstallError::Unsupported`].
//!
//! [`install_package`] suspends until the install ended (the user may take a while on the system's pages). How the
//! system's statuses map is plain Rust ([`session`]), tested on every host.
//!
//! (stage 21) A KompozR library: the umbrella `kompoz` links it (`kompoz::installer`, feature
//! `installer`); an app on the crates directly names it once:
//! `kompoz_platform::link_libraries!(kompoz_installer);`.

#![deny(unsafe_code)]

#[cfg(target_os = "android")]
mod android;
// (Kotlin's toString() of its enums: `cargo xtask kotlin-index`'s)
mod kotlin_names;
pub mod session;

use kompoz_runtime::KotlinProperties;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

// (stage 21) The library's installer: on Android KompozPackageInstaller found as the natives load (where the app's
// classes are), the backend set then; none elsewhere.
fn start(_: &kompoz_platform_sys::library::Start) {}

#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-installer").on_jni_load(jni_load).on_start(start)
);
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-installer").on_start(start));

/// How a package is installed.
#[derive(Clone, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct InstallOptions {
    /// The package's name, where it is known (`setAppPackageName`: the system refuses an APK of another package);
    /// the updater's, the app's own.
    pub package_name: Option<String>,
    /// Whether the system's confirmation is shown (true); false asks for none on Android 12+ (`USER_ACTION_NOT_REQUIRED`:
    /// counted only where the app is the package's installer of record and has `UPDATE_PACKAGES_WITHOUT_USER_ACTION`,
    /// as the updater's module declares; otherwise the user still confirms).
    pub require_user_action: bool,
}

impl Default for InstallOptions {
    fn default() -> InstallOptions {
        InstallOptions { package_name: None, require_user_action: true }
    }
}

/// Install options (Kotlin's constructor, its defaults [`InstallOptions::default`]'s).
///
/// Kotlin: `InstallOptions(packageName: String? = null, requireUserAction: Boolean = true)`
#[allow(non_snake_case)]
pub fn InstallOptions(package_name: Option<String>, require_user_action: bool) -> InstallOptions {
    InstallOptions { package_name, require_user_action }
}

/// Where an install is, as it goes.
///
/// Kotlin: `InstallState`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum InstallState {
    /// The system's "install unknown apps" page is open: the install goes on once the user allows it.
    RequiresPermission,
    /// Allowed: the package being written into the system's session.
    Installing,
    /// The system's confirmation is showing: the install goes on once the user answers.
    PendingUserAction,
}

/// Why a package wasn't installed.
///
/// Kotlin: `InstallError`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum InstallError {
    /// This platform installs no package ([`is_package_installer_available`]), or the library's Android module isn't
    /// in the app.
    Unsupported,
    /// The file isn't there.
    NotFound(PathBuf),
    /// The user didn't allow the app to install packages ("install unknown apps"), or its page couldn't be opened.
    NotAuthorized,
    /// The user dismissed the system's confirmation (`STATUS_FAILURE_ABORTED`).
    Aborted,
    /// It is signed with another key than the installed package (`STATUS_FAILURE_CONFLICT`).
    ConflictingSignature,
    /// It isn't for this device (its ABI, its SDK level), or its version is lower (`STATUS_FAILURE_INCOMPATIBLE`).
    Incompatible,
    /// No room for it (`STATUS_FAILURE_STORAGE`).
    Storage,
    /// The system or a policy blocked it (`STATUS_FAILURE_BLOCKED`).
    Blocked,
    /// It isn't a valid package (`STATUS_FAILURE_INVALID`).
    Invalid,
    /// Another failure: the system's status code where it gave one, and its message.
    Failed { code: Option<i32>, message: String },
}

impl fmt::Display for InstallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InstallError::Unsupported => f.write_str("no package is installed on this platform"),
            InstallError::NotFound(p) => write!(f, "{} isn't there", p.display()),
            InstallError::NotAuthorized => f.write_str("not allowed to install packages"),
            InstallError::Aborted => f.write_str("the install was aborted"),
            InstallError::ConflictingSignature => f.write_str("the package is signed with another key"),
            InstallError::Incompatible => f.write_str("the package isn't for this device"),
            InstallError::Storage => f.write_str("no room for the package"),
            InstallError::Blocked => f.write_str("the install was blocked"),
            InstallError::Invalid => f.write_str("the package is invalid"),
            InstallError::Failed { code: Some(code), message } => write!(f, "the install failed ({code}): {message}"),
            InstallError::Failed { code: None, message } => write!(f, "the install failed: {message}"),
        }
    }
}

impl std::error::Error for InstallError {}

/// The system's installer, as the library calls it ([`set_package_installer_backend`]; KompozPackageInstaller on
/// Android, a test's): each call answers at once, what comes later told to [`session::deliver`] for the install's id.
pub trait PackageInstallerBackend: Send + Sync {
    /// Whether the user lets the app install packages ("install unknown apps").
    fn can_request_installs(&self) -> bool;
    /// The system's "install unknown apps" page for the app opened; the answer told for `id` as the app's activity
    /// resumes ([`session::Event::Permission`]). False where the page couldn't be opened.
    fn ask_permission(&self, id: i32) -> bool;
    /// The APK at `apk` given to a session as `options` say; its statuses told for `id` ([`session::Event::Status`]).
    /// False where it couldn't be started.
    fn install(&self, id: i32, apk: &Path, options: &InstallOptions) -> bool;
}

static BACKEND: RwLock<Option<Arc<dyn PackageInstallerBackend>>> = RwLock::new(None);

/// The platform's installer from now on (set as the app's library loads on Android; a test's; none: there is none).
pub fn set_package_installer_backend(backend: Option<Arc<dyn PackageInstallerBackend>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The platform's installer, if it has one.
pub fn package_installer_backend() -> Option<Arc<dyn PackageInstallerBackend>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether this platform installs packages (Android, with the library's module in the app).
///
/// Kotlin: `isPackageInstallerAvailable(): Boolean`
pub fn is_package_installer_available() -> bool {
    package_installer_backend().is_some()
}

/// Whether the user lets the app install packages now ("install unknown apps"; [`install_package`] asks where not).
///
/// Kotlin: `canRequestPackageInstalls(): Boolean`
pub fn can_request_package_installs() -> bool {
    package_installer_backend().is_some_and(|b| b.can_request_installs())
}

/// Installs the APK at `apk` as `options` say, `on_state` told where it is as it goes; suspends until it ended.
///
/// Kotlin: `installPackage(apk: String, options: InstallOptions = InstallOptions(), onState: (InstallState) -> Unit = { }): Result<Unit>`
pub async fn install_package(
    apk: impl Into<PathBuf>,
    options: InstallOptions,
    on_state: impl FnMut(InstallState),
) -> Result<(), InstallError> {
    let backend = package_installer_backend().ok_or(InstallError::Unsupported)?;
    install_package_with(backend, apk.into(), options, on_state).await
}

/// The same, through `backend`.
pub async fn install_package_with(
    backend: Arc<dyn PackageInstallerBackend>,
    apk: PathBuf,
    options: InstallOptions,
    mut on_state: impl FnMut(InstallState),
) -> Result<(), InstallError> {
    use session::{Event, InstallStep, Session, step};
    if !apk.is_file() {
        return Err(InstallError::NotFound(apk));
    }
    if !backend.can_request_installs() {
        on_state(InstallState::RequiresPermission);
        let session = Session::open();
        if !backend.ask_permission(session.id()) {
            return Err(InstallError::NotAuthorized);
        }
        loop {
            match session.next().await {
                Event::Permission(true) => break,
                Event::Permission(false) => return Err(InstallError::NotAuthorized),
                Event::Status(..) => {}
            }
        }
        on_state(InstallState::Installing);
    }
    let session = Session::open();
    if !backend.install(session.id(), &apk, &options) {
        return Err(InstallError::Failed {
            code: None,
            message: "the system's PackageInstaller session couldn't be started".into(),
        });
    }
    loop {
        let Event::Status(status, message) = session.next().await else { continue };
        match step(status, &message) {
            InstallStep::UserAction => on_state(InstallState::PendingUserAction),
            InstallStep::Done => return Ok(()),
            InstallStep::Failed(error) => return Err(error),
        }
    }
}
