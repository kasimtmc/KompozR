//! KompozR's app updater, a KompozR library: an app updating itself from its GitHub releases, with Play's in-app
//! update API's names (`AppUpdateManager`, `AppUpdateInfo`, `startUpdate`, `completeUpdate`, `requestUpdateFlow`).
//!
//! ```ignore
//! use kompoz::updater::prelude::*;
//!
//! let updates = AppUpdateManager::create(kompoz::app_updates!());   // the manifest's [package.metadata.kompoz.updates]
//! // in a composable: provide it, collect its state
//! let state = updates.state().collect_as_state();
//! match state.get() {
//!     AppUpdateState::Available(info) => { /* "Raf 0.2.0 is out": updates.update() */ }
//!     AppUpdateState::RestartRequired { .. } => { /* when nothing is being copied: updates.restart() */ }
//!     _ => {}
//! }
//! ```
//!
//! - **The release**: GitHub's latest (`/releases/latest`; with `prereleases`, the newest of `/releases`), newer only
//!   by SemVer 2.0.0's precedence; asked with the last answer's ETag; checked 20 s after the start (unless less than
//!   12 h ago) and every 12 h while the app runs and `auto_check` is on (kept in the library's DataStore). No check
//!   while the app isn't running.
//! - **Trust**: HTTPS only; the files must be the repository's downloads; `SHA256SUMS` required (`kompoz package`
//!   writes it), and with `updates.public_key` in the manifest its signify signature (`SHA256SUMS.sig`, Ed25519)
//!   checked before it is read; the download hashed as it comes and compared, its length too.
//! - **The file**: by how this copy was installed ([`InstallKind`]: AppImage, Flatpak, pacman, deb, rpm, tar, the
//!   Windows zip, the macOS app, the APK; a store's or a cargo build's updates itself not), picked by its name's
//!   ending among the release's files.
//! - **Restarts are the app's**: after a desktop install the state is `RestartRequired` until the app calls
//!   [`AppUpdateManager::restart`] (the new version started with `KOMPOZ_UPDATE_WAIT`, this one quits as it always
//!   does). The new one waits for the old one to end before it claims the app's single instance.
//!
//! A store flavor builds without the updater (the umbrella's feature `updater` off): Google Play restricts
//! `REQUEST_INSTALL_PACKAGES`, F-Droid forbids self-updates.
//!
//! (stage 20) A KompozR library: the umbrella `kompoz` has it with its feature `updater` (`kompoz::updater`,
//! `kompoz::app_updates!()`); an app on the crates directly names it once:
//! `kompoz_platform::link_libraries!(kompoz_updater);`.

// (`app_updates!()` names `::kompoz_updater::AppUpdateConfig`, here too)
extern crate self as kompoz_updater;

mod assets;
mod config;
mod download;
mod install;
mod kind;
// (written by `cargo xtask kotlin-index`)
mod kotlin_names;
mod release;
mod restart;
mod state;
mod store;
mod sums;
mod ui;
mod version;

#[cfg(test)]
mod tests;

pub use config::{AppUpdateConfig, CHECK_INTERVAL, FIRST_CHECK_DELAY};
pub use kind::InstallKind;
pub use restart::WAIT_VARIABLE;
pub use state::{
    AppUpdateInfo, AppUpdateManager, AppUpdateManagerFactory, AppUpdateResult, AppUpdateState, LocalAppUpdateManager,
    ReleaseAsset, UpdateAvailability, UpdateError,
};
#[cfg(feature = "material3")]
pub use ui::AppUpdateCard;
#[cfg(feature = "resources")]
pub use ui::app_update_status;
pub use ui::{AppUpdateCardState, remember_app_update_state};

/// The library's registration: started as the Windows zip's elevated swap step (`--kompoz-update-apply`), that
/// step and the process's end; else a restarted version waits for the old one to end (`KOMPOZ_UPDATE_WAIT`) as the app
/// starts — the register hooks run before the app claims its single instance, so the new one is the first.
fn register() {
    // (the Windows zip's elevated swap step: the program re-run by UAC, which swaps and exits here)
    #[cfg(windows)]
    install::windows::run_from_arguments();
    restart::finish_restart();
    // (a Flatpak's restart: the old version's lock to wait on, its pid being another sandbox's)
    #[cfg(target_os = "linux")]
    install::linux::flatpak::finish_restart();
}

/// Android: KompozUpdater (the library's Android module) found as the app's library loads.
#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    install::android::java::load(&load.env());
}

// (the APK's install: the package installer, its Android module and its backend, linked with the updater)
kompoz_platform_sys::link_libraries!(kompoz_package_installer);

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-updater").on_register(register).on_jni_load(jni_load)
);
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-updater").on_register(register));

/// What an app's update code uses (`import dev.kompozr.updater.*`).
pub mod prelude {
    #[cfg(feature = "material3")]
    pub use crate::AppUpdateCard;
    #[cfg(feature = "resources")]
    pub use crate::app_update_status;
    pub use crate::{AppUpdateCardState, remember_app_update_state};
    pub use crate::{
        AppUpdateConfig, AppUpdateInfo, AppUpdateManager, AppUpdateManagerFactory, AppUpdateResult, AppUpdateState,
        InstallKind, LocalAppUpdateManager, ReleaseAsset, UpdateAvailability, UpdateError,
    };
}
