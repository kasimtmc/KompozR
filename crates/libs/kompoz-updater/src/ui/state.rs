//! The card's state holder (Compose's `remember…State`): the manager's state and its `auto_check` collected in the
//! composition, what the card shows read from them, its buttons' actions the manager's. A card of the app's own uses
//! it too.

use crate::state::{AppUpdateManager, AppUpdateState, LocalAppUpdateManager};
use kompoz_runtime::{State, kompozable, remember_keyed};
use std::fmt;

/// What an update card shows and does, the manager's state collected ([`remember_app_update_state`]): read in a
/// composition, what reads it recomposes as the update moves on.
///
/// Kotlin: `AppUpdateCardState`
#[derive(Clone)]
pub struct AppUpdateCardState {
    manager: AppUpdateManager,
    state: State<AppUpdateState>,
    auto_check: State<bool>,
}

impl PartialEq for AppUpdateCardState {
    /// The same manager's.
    fn eq(&self, other: &Self) -> bool {
        self.manager == other.manager
    }
}

impl fmt::Debug for AppUpdateCardState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppUpdateCardState").field("manager", &self.manager).finish()
    }
}

/// The card's state for `manager` (by default [`LocalAppUpdateManager`]'s), kept across compositions while the
/// manager stays (Compose's `remember…State`).
///
/// Kotlin: `rememberAppUpdateState(manager: AppUpdateManager = LocalAppUpdateManager.current): AppUpdateCardState`
#[kompozable]
pub fn remember_app_update_state(
    #[default(LocalAppUpdateManager.current())] manager: AppUpdateManager,
) -> AppUpdateCardState {
    let state = manager.state().collect_as_state();
    let auto_check = manager.auto_check().collect_as_state();
    remember_keyed(manager.clone(), move || AppUpdateCardState { manager, state, auto_check })
}

impl AppUpdateCardState {
    /// The manager it is of.
    ///
    /// Kotlin: `manager: AppUpdateManager`
    pub fn manager(&self) -> AppUpdateManager {
        self.manager.clone()
    }

    /// The app's name, as the card says it ("Raf"; the config's).
    ///
    /// Kotlin: `appName: String`
    pub fn app_name(&self) -> String {
        self.manager.config().app_name.clone()
    }

    /// The version running ("0.1.0"; the config's).
    ///
    /// Kotlin: `currentVersion: String`
    pub fn current_version(&self) -> String {
        self.manager.config().current_version.clone()
    }

    /// Where the update is (observable: what reads it recomposes as it changes).
    ///
    /// Kotlin: `state: AppUpdateState`
    pub fn state(&self) -> AppUpdateState {
        self.state.get()
    }

    /// Whether the updater checks by itself (observable).
    ///
    /// Kotlin: `autoCheck: Boolean`
    pub fn auto_check(&self) -> bool {
        self.auto_check.get()
    }

    /// Whether an update is under way: a check, a download, an install, a restart waiting (the card's "Check" is
    /// off meanwhile; observable).
    ///
    /// Kotlin: `busy: Boolean`
    pub fn busy(&self) -> bool {
        self.state.with(AppUpdateState::is_busy)
    }

    /// Whether this copy installs its updates itself (else "Update" is the release page).
    ///
    /// Kotlin: `canInstall: Boolean`
    pub fn can_install(&self) -> bool {
        self.manager.can_install()
    }

    /// How much of the download is in, 0 to 1, while it downloads (observable); none otherwise, or while its size
    /// isn't known.
    ///
    /// Kotlin: `fraction: Float?`
    pub fn fraction(&self) -> Option<f32> {
        self.state.with(|s| match s {
            AppUpdateState::Downloading { bytes_downloaded, total_bytes_to_download, .. }
                if *total_bytes_to_download > 0 =>
            {
                Some((*bytes_downloaded as f64 / *total_bytes_to_download as f64).clamp(0.0, 1.0) as f32)
            }
            _ => None,
        })
    }

    /// A check shown as it runs (the card's "Check"; [`AppUpdateManager::check_for_update`]).
    ///
    /// Kotlin: `check()`
    pub fn check(&self) {
        self.manager.check_for_update();
    }

    /// The update downloaded, verified and installed ([`AppUpdateManager::update`]); the release page where this
    /// copy doesn't install itself.
    ///
    /// Kotlin: `update()`
    pub fn update(&self) {
        self.manager.update();
    }

    /// The download stopped ([`AppUpdateManager::cancel`]).
    ///
    /// Kotlin: `cancel()`
    pub fn cancel(&self) {
        self.manager.cancel();
    }

    /// The new version started and this one quit ([`AppUpdateManager::restart`]; `RestartRequired` only).
    ///
    /// Kotlin: `restart()`
    pub fn restart(&self) {
        self.manager.restart();
    }

    /// The automatic checks turned on or off (kept; [`AppUpdateManager::set_auto_check`]).
    ///
    /// Kotlin: `setAutoCheck(on: Boolean)`
    pub fn set_auto_check(&self, on: bool) {
        self.manager.set_auto_check(on);
    }

    /// The release's page opened ([`AppUpdateManager::open_release_page`]).
    ///
    /// Kotlin: `openReleasePage()`
    pub fn open_release_page(&self) {
        self.manager.open_release_page();
    }
}
