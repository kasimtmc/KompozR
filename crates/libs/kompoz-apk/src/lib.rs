//! KompozR's APK files, a KompozR library (stage 21): what an APK is before it is installed — its package name, label,
//! version, SDK levels, the permissions it asks for, its icon — and, with the feature `install`, the APK installed:
//! the same API on every platform, with a query of whether this platform can ([`is_apk_available`]). A file
//! manager shows an APK's details and installs it with it.
//!
//! ```text
//! val info = apkInfo(path).getOrNull() ?: return
//! Text("${info.label} ${info.versionName} (${info.packageName})")
//! info.icon?.let { Image(bitmap = decodePng(it), contentDescription = null) }
//! scope.launch { installApk(path) { state -> status = "$state" } }       // feature install
//! ```
//!
//! - **Android** (`KompozApk`, a Kotlin object of the library's `android/` module): PackageManager's
//!   `getPackageArchiveInfo` with `GET_PERMISSIONS`, the archive's `sourceDir` and `publicSourceDir` set to the file so
//!   that `loadLabel` and `loadIcon` read its own resources; the icon drawn into a bitmap of the asked size, a PNG.
//!   [`install_apk`] is kompoz-package-installer's session, the APK's own package name given (the system refuses
//!   another package's APK under it); its Android module brings `REQUEST_INSTALL_PACKAGES`, so an app that only
//!   reads APKs leaves the feature out.
//! - Linux, Windows, macOS, the web and the headless platform read no APK: [`ApkError::Unsupported`]. (An APK is a
//!   zip of a binary XML manifest and resources: a reader of its own is possible later.)
//!
//! [`apk_info`] reads the file on the calling thread: an app listing a folder of APKs does it off the UI thread. How
//! the details cross JNI is plain Rust, tested on every host.
//!
//! (stage 21) A KompozR library: the umbrella `kompoz` links it (`kompoz::apk`, feature `apk`; `apk-install` with the
//! install); an app on the crates directly names it once: `kompoz_platform::link_libraries!(kompoz_apk);`.

#![deny(unsafe_code)]

#[cfg(target_os = "android")]
mod android;
mod decode;

use kompoz_runtime::KotlinProperties;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

pub use decode::decode_info;
#[cfg(feature = "install")]
pub use kompoz_package_installer::{InstallError, InstallState};

// (stage 21) The library's installer: on Android KompozApk found as the natives load, the backend set then.
fn start(_: &kompoz_platform_sys::library::Start) {}

#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-apk").on_jni_load(jni_load).on_start(start)
);
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-apk").on_start(start));

#[cfg(feature = "install")]
kompoz_platform_sys::link_libraries!(kompoz_package_installer);

/// What an APK is (PackageManager's `PackageInfo` of the archive, in its names).
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default, KotlinProperties)]
pub struct ApkInfo {
    /// Its package name (`com.example.notes`).
    pub package_name: String,
    /// Its label as people see it (its own resources', in the device's language).
    pub label: String,
    /// Its version's name (`1.2.0`), where it has one.
    pub version_name: Option<String>,
    /// Its version code (`longVersionCode`).
    pub version_code: i64,
    /// The lowest SDK level it runs on, and the one it targets.
    pub min_sdk: i32,
    pub target_sdk: i32,
    /// The permissions it asks for (`requestedPermissions`), in its manifest's order.
    pub permissions: Vec<String>,
    /// Its icon, a PNG of the size asked for (none where it has none, or none was asked for).
    pub icon: Option<Vec<u8>>,
}

/// Why an APK couldn't be read or installed.
///
/// Kotlin: `ApkError`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ApkError {
    /// This platform reads no APK ([`is_apk_available`]), or the library's Android module isn't in the app.
    Unsupported,
    /// The file isn't there.
    NotFound(PathBuf),
    /// It isn't an APK the system reads (`getPackageArchiveInfo` gave nothing).
    Invalid,
    /// What the system said went wrong otherwise, in its words.
    Failed(String),
}

impl fmt::Display for ApkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApkError::Unsupported => f.write_str("no APK is read on this platform"),
            ApkError::NotFound(p) => write!(f, "{} isn't there", p.display()),
            ApkError::Invalid => f.write_str("not an APK"),
            ApkError::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for ApkError {}

/// The platform's APK reader ([`set_apk_backend`]; KompozApk on Android, a test's): called on the caller's thread.
pub trait ApkBackend: Send + Sync {
    /// What the APK at `path` is, its icon `icon_size` pixels square (none: no icon).
    fn info(&self, path: &Path, icon_size: Option<u32>) -> Result<ApkInfo, ApkError>;
}

static BACKEND: RwLock<Option<Arc<dyn ApkBackend>>> = RwLock::new(None);

/// The platform's APK reader from now on (set as the app's library loads on Android; a test's; none: there is none).
pub fn set_apk_backend(backend: Option<Arc<dyn ApkBackend>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The platform's APK reader, if it has one.
pub fn apk_backend() -> Option<Arc<dyn ApkBackend>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether this platform reads APKs (Android, with the library's module in the app).
///
/// Kotlin: `isApkAvailable(): Boolean`
pub fn is_apk_available() -> bool {
    apk_backend().is_some()
}

/// What the APK at `path` is, its icon a PNG `icon_size` pixels square (none: without its icon). Reads the file on
/// this thread.
///
/// Kotlin: `apkInfo(path: String, iconSize: Int? = 96): Result<ApkInfo>`
pub fn apk_info(path: impl AsRef<Path>, icon_size: Option<u32>) -> Result<ApkInfo, ApkError> {
    let backend = apk_backend().ok_or(ApkError::Unsupported)?;
    let path = path.as_ref();
    if !path.is_file() {
        return Err(ApkError::NotFound(path.to_path_buf()));
    }
    backend.info(path, icon_size)
}

/// Installs the APK at `path` (its own package name given to the system), `on_state` told where it is as it goes;
/// suspends until it ended. With the feature `install`.
///
/// Kotlin: `installApk(path: String, onState: (InstallState) -> Unit = { }): Result<Unit>`
#[cfg(feature = "install")]
pub async fn install_apk(path: impl AsRef<Path>, on_state: impl FnMut(InstallState)) -> Result<(), InstallError> {
    let path = path.as_ref().to_path_buf();
    let package_name = apk_info(&path, None).ok().map(|i| i.package_name).filter(|n| !n.is_empty());
    let options = kompoz_package_installer::InstallOptions { package_name, require_user_action: true };
    kompoz_package_installer::install_package(path, options, on_state).await
}
