//! The updater's state and its manager: [`AppUpdateManager`] (Play's `AppUpdateManager` in its names, one for the
//! app, `LocalAppUpdateManager` in composition) checks, downloads, verifies and hands the file to the install of the
//! copy's kind, its [`AppUpdateState`] a flow the UI collects:
//!
//! ```text
//!  start (+20 s unless checked < 12 h ago, then every 12 h while auto_check and the app runs)    check_for_update()
//!  Idle ──> Checking ──> UpToDate          (an automatic check shows no Checking, its failure leaves the state)
//!               └──> Failed(Http | RateLimited | NoRelease | BadRelease)
//!  Available ──start_update()──> Downloading ──> Verifying ──> Downloaded ──complete_update()──> Installing
//!      │ cancel() <─┘ Http, NoChecksum, NoSignature, BadSignature, ChecksumMismatch ──> Failed
//!      └ a copy that doesn't install itself: the release page
//!  Installing ──> RestartRequired (desktop: the app calls restart() when it judges right) ──> Restarting
//!            ├──> RequiresPermission / PendingUserAction (Android) ──> the system replaces the process
//!            ├──> InstallingBySystem (a Flatpak bundle in the software center) ──> the new version's next start
//!            └──> Failed(NotAuthorized | NoPolkit | InstallFailed …)
//!  (the new version's first start) Installed, once
//! ```
//!
//! One thing at a time: a check while one runs, or while an update is downloaded or installed, is ignored. The HTTP
//! exchanges, the hashing and the files' work run on the coroutines' workers; the state is set on the UI thread.

use crate::assets;
use crate::config::AppUpdateConfig;
use crate::download::download;
use crate::install::{InstallEvents, InstallJob, Installed, Installer};
use crate::kind::{Detected, Environment, InstallKind, SystemEnvironment};
use crate::release::{Answer, Release, ReleaseClient};
use crate::restart::Restart;
use crate::store::{Saved, Store};
use crate::sums::{self, SIGNATURE, SIGNATURE_LIMIT, SUMS, SUMS_LIMIT};
use crate::version::Version;
use kompoz_coroutines::{
    AsFlow, CoroutineContext, CoroutineScope, Dispatcher, Flow, Job, MutableStateFlow, StateFlow, flow,
};
use kompoz_http::{HttpClientEngine, HttpException};
use kompoz_runtime::KompozitionLocal;
use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime};

/// A file of a release.
///
/// Kotlin: `ReleaseAsset`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    /// Its download (`https://github.com/<owner>/<repo>/releases/download/<tag>/<name>`).
    pub url: String,
    pub size: u64,
    pub content_type: String,
}

/// Whether an update is there (Play's `UpdateAvailability`).
///
/// Kotlin: `UpdateAvailability`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UpdateAvailability {
    Unknown,
    UpdateNotAvailable,
    UpdateAvailable,
    /// An update is being downloaded or installed.
    DeveloperTriggeredUpdateInProgress,
}

/// The newest release and what this copy would do with it (Play's `AppUpdateInfo`).
///
/// Kotlin: `AppUpdateInfo`
#[derive(Clone, Debug, PartialEq)]
pub struct AppUpdateInfo {
    pub update_availability: UpdateAvailability,
    /// Its version (`0.2.0`).
    pub available_version: String,
    /// Its tag (`v0.2.0`).
    pub tag: String,
    pub prerelease: bool,
    /// When it was published (GitHub's ISO 8601 time).
    pub published_at: String,
    /// Its notes (Markdown).
    pub release_notes: String,
    /// Its page.
    pub release_page: String,
    /// All its files.
    pub assets: Vec<ReleaseAsset>,
    /// The files this copy installs (empty: none for it, or it doesn't install itself).
    pub install_assets: Vec<ReleaseAsset>,
    pub total_bytes_to_download: u64,
}

/// What [`AppUpdateManager::request_update_flow`] tells (Play KTX's `AppUpdateResult`).
///
/// Kotlin: `AppUpdateResult`
#[derive(Clone, Debug, PartialEq)]
pub enum AppUpdateResult {
    NotAvailable,
    /// A release newer than this copy, told once for each version (a notice's).
    Available(AppUpdateInfo),
    /// An update on its way (downloading, installing, a restart waiting).
    InProgress(AppUpdateState),
    Downloaded(AppUpdateInfo),
}

/// Where the updater is.
///
/// Kotlin: `AppUpdateState`
#[derive(Clone, Debug, PartialEq)]
pub enum AppUpdateState {
    Idle,
    Checking,
    UpToDate {
        checked_at: SystemTime,
    },
    Available(AppUpdateInfo),
    Downloading {
        info: AppUpdateInfo,
        bytes_downloaded: u64,
        total_bytes_to_download: u64,
    },
    Verifying(AppUpdateInfo),
    Downloaded(AppUpdateInfo),
    /// Android: "install unknown apps" asked for.
    RequiresPermission(AppUpdateInfo),
    /// pkexec's or UAC's prompt, the portal, Android's screen.
    Installing(AppUpdateInfo),
    /// Android: the system's confirmation is showing.
    PendingUserAction(AppUpdateInfo),
    /// Desktop: the update handed to the system's software center (a Flatpak bundle), which installs it; this
    /// process runs the old version until it quits, the next start is the new one.
    InstallingBySystem(AppUpdateInfo),
    /// Desktop: the new version is in place; this process still runs the old one until the app calls `restart()`.
    RestartRequired {
        version: String,
    },
    /// `restart()` called.
    Restarting,
    /// Once, on the first start of the new version.
    Installed {
        version: String,
    },
    Failed {
        info: Option<AppUpdateInfo>,
        error: UpdateError,
    },
}

impl AppUpdateState {
    /// The release it is about, where it is about one.
    pub fn info(&self) -> Option<&AppUpdateInfo> {
        match self {
            AppUpdateState::Available(info)
            | AppUpdateState::Downloading { info, .. }
            | AppUpdateState::Verifying(info)
            | AppUpdateState::Downloaded(info)
            | AppUpdateState::RequiresPermission(info)
            | AppUpdateState::Installing(info)
            | AppUpdateState::PendingUserAction(info)
            | AppUpdateState::InstallingBySystem(info) => Some(info),
            AppUpdateState::Failed { info, .. } => info.as_ref(),
            _ => None,
        }
    }

    /// Whether an update is under way (nothing else starts meanwhile): checking, downloading, installing, or a
    /// restart waiting.
    pub fn is_busy(&self) -> bool {
        matches!(
            self,
            AppUpdateState::Checking
                | AppUpdateState::Downloading { .. }
                | AppUpdateState::Verifying(_)
                | AppUpdateState::Downloaded(_)
                | AppUpdateState::RequiresPermission(_)
                | AppUpdateState::Installing(_)
                | AppUpdateState::PendingUserAction(_)
                | AppUpdateState::InstallingBySystem(_)
                | AppUpdateState::RestartRequired { .. }
                | AppUpdateState::Restarting
        )
    }
}

/// Why an update didn't happen.
///
/// Kotlin: `UpdateError`
#[derive(Clone, Debug)]
pub enum UpdateError {
    /// Offline, a timeout, a server's error … (Ktor's exception).
    Http(HttpException),
    /// GitHub's rate limit (60 requests an hour without a token), until `reset_at`.
    RateLimited {
        reset_at: Option<SystemTime>,
    },
    /// The repository has no release (for this copy: none that isn't a pre-release).
    NoRelease,
    /// A release that can't be used: its answer malformed, a file not the repository's, two files for this copy.
    BadRelease(String),
    /// No file for this kind and architecture.
    NoAsset,
    /// No SHA256SUMS, or no line in it for the file.
    NoChecksum,
    /// A key in the manifest, and no SHA256SUMS.sig.
    NoSignature,
    /// The signature doesn't verify with the manifest's key.
    BadSignature,
    /// The download isn't what SHA256SUMS says (its SHA-256 or its length).
    ChecksumMismatch {
        file: String,
    },
    /// A folder or file the update needs to write can't be.
    NotWritable(PathBuf),
    /// No pkexec, or no authentication agent (exit 127).
    NoPolkit,
    /// The prompt dismissed (pkexec's 126, UAC declined, Android's permission refused).
    NotAuthorized,
    InstallFailed {
        code: Option<i32>,
        message: String,
    },
    /// PackageInstaller's: aborted.
    Aborted,
    /// PackageInstaller's: signed with another key than the installed app.
    ConflictingSignature,
    /// PackageInstaller's: not for this device (or a lower version code).
    Incompatible,
    /// PackageInstaller's: no room.
    Storage,
    /// PackageInstaller's: blocked by a policy.
    Blocked,
    /// PackageInstaller's: the APK is malformed.
    Invalid,
    Cancelled,
}

impl PartialEq for UpdateError {
    /// Equal kinds with equal details; two HTTP failures by what they say (Ktor's exceptions have no equality).
    fn eq(&self, other: &Self) -> bool {
        use UpdateError::*;
        match (self, other) {
            (Http(a), Http(b)) => a.kotlin_class() == b.kotlin_class() && a.to_string() == b.to_string(),
            (RateLimited { reset_at: a }, RateLimited { reset_at: b }) => a == b,
            (BadRelease(a), BadRelease(b)) => a == b,
            (ChecksumMismatch { file: a }, ChecksumMismatch { file: b }) => a == b,
            (NotWritable(a), NotWritable(b)) => a == b,
            (InstallFailed { code: a, message: m }, InstallFailed { code: b, message: n }) => a == b && m == n,
            _ => std::mem::discriminant(self) == std::mem::discriminant(other) && !matches!(self, Http(_)),
        }
    }
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UpdateError::Http(e) => write!(f, "{e}"),
            UpdateError::RateLimited { .. } => f.write_str("GitHub's rate limit was reached"),
            UpdateError::NoRelease => f.write_str("no release"),
            UpdateError::BadRelease(why) => write!(f, "the release can't be used: {why}"),
            UpdateError::NoAsset => f.write_str("the release has no file for this install"),
            UpdateError::NoChecksum => write!(f, "the release's {SUMS} is missing, or has no line for the file"),
            UpdateError::NoSignature => write!(f, "the release's {SIGNATURE} is missing"),
            UpdateError::BadSignature => write!(f, "the release's {SIGNATURE} isn't made by the app's key"),
            UpdateError::ChecksumMismatch { file } => write!(f, "{file} isn't the file {SUMS} names"),
            UpdateError::NotWritable(path) => write!(f, "{} can't be written", path.display()),
            UpdateError::NoPolkit => f.write_str("no polkit authentication agent"),
            UpdateError::NotAuthorized => f.write_str("not authorized"),
            UpdateError::InstallFailed { code, message } => match code {
                Some(code) => write!(f, "the install failed ({code}): {message}"),
                None => write!(f, "the install failed: {message}"),
            },
            UpdateError::Aborted => f.write_str("the install was aborted"),
            UpdateError::ConflictingSignature => f.write_str("the update is signed with another key"),
            UpdateError::Incompatible => f.write_str("the update isn't for this device"),
            UpdateError::Storage => f.write_str("no room for the update"),
            UpdateError::Blocked => f.write_str("the install was blocked"),
            UpdateError::Invalid => f.write_str("the update's package is invalid"),
            UpdateError::Cancelled => f.write_str("cancelled"),
        }
    }
}

impl std::error::Error for UpdateError {}

// ---- the manager --------------------------------------------------------------------------------------------

/// What a manager is made of besides its config: the real system's, or a test's.
pub(crate) struct Parts {
    pub environment: Arc<dyn Environment>,
    /// The HTTP engine (the platform's where none).
    pub engine: Option<Arc<dyn HttpClientEngine>>,
    pub store: Store,
    /// The updates' folder (downloads, the last answer): none where the app has no cache folder.
    pub updates_dir: Option<PathBuf>,
    pub installer_for: Rc<dyn Fn(&Detected) -> Option<Rc<dyn Installer>>>,
    /// The app's quit (`exit_application`).
    pub exit: Rc<dyn Fn()>,
    /// A page opened (the release page).
    pub open: Option<Rc<dyn Fn(String)>>,
    /// The arguments the app was started with (the restart's).
    pub args: Vec<OsString>,
    /// Rust's name of this machine's architecture (the files' names).
    pub arch: String,
    /// Whether the automatic checks run.
    pub schedule: bool,
}

impl Parts {
    /// The real system's.
    fn system() -> Parts {
        let updates_dir = kompoz_platform_sys::system::app_cache_directory(&kompoz_platform_sys::system::app_id())
            .map(|d| d.join("updates"));
        Parts {
            environment: Arc::new(SystemEnvironment),
            engine: None,
            store: Store::app(),
            updates_dir,
            installer_for: Rc::new(crate::install::installer_for),
            exit: Rc::new(kompoz_ui::window::exit_application),
            open: None,
            args: std::env::args_os().skip(1).collect(),
            arch: std::env::consts::ARCH.into(),
            schedule: true,
        }
    }
}

struct Inner {
    config: AppUpdateConfig,
    version: Result<Version, String>,
    client: Option<ReleaseClient>,
    state: MutableStateFlow<AppUpdateState>,
    auto_check: MutableStateFlow<bool>,
    /// Bumped as each check ends (what a caller waiting for a running check waits on).
    checks: MutableStateFlow<u64>,
    /// Whether the start is done (the settings read, what earlier updates left removed): what a check and a
    /// download wait for.
    ready: MutableStateFlow<bool>,
    detection: Arc<OnceLock<Detected>>,
    store: Store,
    updates_dir: Option<PathBuf>,
    scope: Option<CoroutineScope>,
    checking: Cell<bool>,
    last_result: RefCell<Option<Result<AppUpdateInfo, UpdateError>>>,
    /// The download, verify or install running.
    work: RefCell<Option<Job>>,
    /// The verified file and its SHA-256 (SHA256SUMS' line).
    downloaded: RefCell<Option<(PathBuf, [u8; 32])>>,
    restart: RefCell<Option<Restart>>,
    /// The last answer's release (what a `304` stands for).
    release: RefCell<Option<Release>>,
    saved: RefCell<Option<Saved>>,
    installer_for: Rc<dyn Fn(&Detected) -> Option<Rc<dyn Installer>>>,
    exit: Rc<dyn Fn()>,
    open: Option<Rc<dyn Fn(String)>>,
    args: Vec<OsString>,
    arch: String,
    /// Each state set, in order (a test's).
    #[cfg(test)]
    history: RefCell<Vec<AppUpdateState>>,
}

/// The app's updater (Play's `AppUpdateManager`): one for the app, made once ([`create`](Self::create)) and
/// provided to the composition as [`LocalAppUpdateManager`]; on the UI thread. As it is made it reads its settings,
/// tells how the copy was installed (on a worker), says `Installed` once where the last update took, and schedules
/// its automatic checks.
///
/// Kotlin: `AppUpdateManager`
#[derive(Clone)]
pub struct AppUpdateManager(Rc<Inner>);

impl PartialEq for AppUpdateManager {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for AppUpdateManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppUpdateManager")
            .field("repository", &self.0.config.repository)
            .field("state", &self.0.state.value())
            .finish()
    }
}

kompoz_runtime::tls::thread_local! {
    /// The app's manager, the first made on this (UI) thread: what [`LocalAppUpdateManager`] gives where none is
    /// provided.
    static CURRENT: RefCell<Option<AppUpdateManager>> = const { RefCell::new(None) };
}

/// The app's [`AppUpdateManager`] in composition (`LocalAppUpdateManager.current`): the one provided, else the one
/// the app made.
///
/// # Panics
/// Read where the app made none.
#[allow(non_upper_case_globals)]
pub static LocalAppUpdateManager: KompozitionLocal<AppUpdateManager> = KompozitionLocal::new_static(|| {
    CURRENT.with(|c| c.borrow().clone()).expect(
        "kompoz-updater: no AppUpdateManager: make one with AppUpdateManager::create(kompoz::app_updates!()) and \
         provide it as LocalAppUpdateManager",
    )
});

/// Play's factory's name for [`AppUpdateManager::create`].
///
/// Kotlin: `AppUpdateManagerFactory`
#[derive(Clone, Copy, Debug)]
pub struct AppUpdateManagerFactory;

impl AppUpdateManagerFactory {
    /// [`AppUpdateManager::create`].
    ///
    /// Kotlin: `AppUpdateManagerFactory.create(config: AppUpdateConfig): AppUpdateManager`
    pub fn create(config: AppUpdateConfig) -> AppUpdateManager {
        AppUpdateManager::create(config)
    }
}

/// When the first automatic check runs: `first` after the start, or later where one ran less than `interval` ago
/// (then `interval` after it).
pub(crate) fn first_delay(now: SystemTime, last: Option<SystemTime>, first: Duration, interval: Duration) -> Duration {
    match last.map(|t| now.duration_since(t)) {
        Some(Ok(since)) if since < interval => first.max(interval - since),
        _ => first,
    }
}

/// The last answer's file in the updates' folder.
const ANSWER_FILE: &str = "release.json";

impl AppUpdateManager {
    /// The app's updater for `config` (`kompoz::app_updates!()`'s). Made on the UI thread; the first one made is the
    /// app's ([`LocalAppUpdateManager`]'s default).
    ///
    /// Kotlin: `AppUpdateManagerFactory.create(config)`
    pub fn create(config: AppUpdateConfig) -> AppUpdateManager {
        let manager = AppUpdateManager::with_parts(config, Parts::system());
        CURRENT.with(|c| {
            let mut c = c.borrow_mut();
            if c.is_none() {
                *c = Some(manager.clone());
            }
        });
        manager
    }

    pub(crate) fn with_parts(config: AppUpdateConfig, parts: Parts) -> AppUpdateManager {
        let detection: Arc<OnceLock<Detected>> = Arc::new(OnceLock::new());
        {
            let (slot, env, package) = (detection.clone(), parts.environment.clone(), config.package.clone());
            let detect = move || {
                let _ = slot.set(crate::kind::detect(&*env, &package));
            };
            if cfg!(target_family = "wasm") {
                detect();
            } else {
                kompoz_coroutines::run_in_background(detect);
            }
        }
        let scope = Dispatcher::try_main().map(|d| CoroutineScope::new_supervisor(&d, CoroutineContext::new()));
        if scope.is_none() {
            kompoz_platform_sys::system::log(
                "kompoz-updater: AppUpdateManager made off the UI thread (no main dispatcher): it does nothing",
            );
        }
        let inner = Inner {
            version: config.version(),
            client: ReleaseClient::new(&config, parts.engine),
            config,
            state: MutableStateFlow::new(AppUpdateState::Idle),
            auto_check: MutableStateFlow::new(true),
            checks: MutableStateFlow::new(0),
            ready: MutableStateFlow::new(false),
            detection,
            store: parts.store,
            updates_dir: parts.updates_dir,
            scope,
            checking: Cell::new(false),
            last_result: RefCell::new(None),
            work: RefCell::new(None),
            downloaded: RefCell::new(None),
            restart: RefCell::new(None),
            release: RefCell::new(None),
            saved: RefCell::new(None),
            installer_for: parts.installer_for,
            exit: parts.exit,
            open: parts.open,
            args: parts.args,
            arch: parts.arch,
            #[cfg(test)]
            history: RefCell::new(Vec::new()),
        };
        let manager = AppUpdateManager(Rc::new(inner));
        if let Some(scope) = &manager.0.scope {
            let weak = Rc::downgrade(&manager.0);
            let schedule = parts.schedule && manager.is_supported();
            scope.launch(async move {
                let Some(manager) = weak.upgrade().map(AppUpdateManager) else { return };
                manager.start().await;
                drop(manager);
                if schedule {
                    AppUpdateManager::schedule(weak).await;
                }
            });
        }
        manager
    }

    /// The start: the settings read, `Installed` where the last update took, what earlier updates left removed.
    async fn start(&self) {
        let saved = self.saved().await;
        if saved.installing.as_deref() == Some(self.0.config.current_version.as_str()) {
            self.set_state(AppUpdateState::Installed { version: self.0.config.current_version.clone() });
        }
        if saved.installing.is_some() {
            // (taken, or not: a later update starts anew)
            self.0.store.set_installing(None).await;
            if let Some(s) = self.0.saved.borrow_mut().as_mut() {
                s.installing = None;
            }
        }
        if let Some(dir) = self.0.updates_dir.clone() {
            kompoz_coroutines::with_background(move || clean_updates(&dir)).await;
        }
        let detected = self.detected().await;
        if let Some(installer) = (self.0.installer_for)(&detected) {
            installer.clean_up(&detected);
        }
        self.0.ready.set_value(true);
    }

    /// Once the start is done.
    async fn ready(&self) {
        if !self.0.ready.value() {
            self.0.ready.as_flow().filter(|r| *r).first().await;
        }
    }

    /// Whether the start is done (a test waits for it).
    #[cfg(test)]
    pub(crate) fn loaded(&self) -> bool {
        self.0.ready.value()
    }

    /// The automatic checks: the first after the delay, then every interval while the manager lives.
    async fn schedule(weak: Weak<Inner>) {
        let first = {
            let Some(manager) = weak.upgrade().map(AppUpdateManager) else { return };
            if !manager.detected().await.kind.checks_by_itself() {
                return;
            }
            let saved = manager.saved().await;
            let config = &manager.0.config;
            first_delay(SystemTime::now(), saved.last_check, config.first_check_delay, config.check_interval)
        };
        kompoz_coroutines::delay(first).await;
        loop {
            let interval = {
                let Some(manager) = weak.upgrade().map(AppUpdateManager) else { return };
                if manager.0.auto_check.value() {
                    manager.launch_check(true);
                }
                manager.0.config.check_interval
            };
            kompoz_coroutines::delay(interval).await;
        }
    }

    /// The settings, read once.
    async fn saved(&self) -> Saved {
        if let Some(saved) = self.0.saved.borrow().clone() {
            return saved;
        }
        let saved = self.0.store.load().await;
        let mut slot = self.0.saved.borrow_mut();
        if slot.is_none() {
            self.0.auto_check.set_value(saved.auto_check);
            *slot = Some(saved);
        }
        slot.clone().expect("the settings")
    }

    /// How the copy was installed, told on a worker.
    async fn detected(&self) -> Detected {
        if let Some(d) = self.0.detection.get() {
            return d.clone();
        }
        let slot = self.0.detection.clone();
        kompoz_coroutines::with_background(move || slot.wait().clone()).await
    }

    fn installer(&self) -> Option<(Detected, Rc<dyn Installer>)> {
        let detected = self.0.detection.wait().clone();
        let installer = (self.0.installer_for)(&detected)?;
        Some((detected, installer))
    }

    /// The one way the state is set (a test's [`history`](Self::history) has each; crate-wide: the card's tests set
    /// the states they show).
    pub(crate) fn set_state(&self, state: AppUpdateState) {
        #[cfg(test)]
        if self.0.state.value() != state {
            self.0.history.borrow_mut().push(state.clone());
        }
        self.0.state.set_value(state);
    }

    /// Every state the manager went through, in order (a collector of [`state`](Self::state) may miss one: a
    /// state flow is conflated).
    #[cfg(test)]
    pub(crate) fn history(&self) -> Vec<AppUpdateState> {
        self.0.history.borrow().clone()
    }

    // ---- the API ----

    /// What it was made with (`app_updates!()`'s): the releases' repository, the app's name and version, the key,
    /// the checks' times.
    ///
    /// Kotlin: `config: AppUpdateConfig`
    pub fn config(&self) -> &AppUpdateConfig {
        &self.0.config
    }

    /// Whether the platform has the updater (not the web).
    ///
    /// Kotlin: `isSupported: Boolean`
    pub fn is_supported(&self) -> bool {
        !cfg!(target_family = "wasm")
    }

    /// The state, as it changes.
    ///
    /// Kotlin: `state: StateFlow<AppUpdateState>`
    pub fn state(&self) -> StateFlow<AppUpdateState> {
        self.0.state.as_state_flow()
    }

    /// Whether the updater checks by itself (kept; on unless turned off).
    ///
    /// Kotlin: `autoCheck: StateFlow<Boolean>`
    pub fn auto_check(&self) -> StateFlow<bool> {
        self.0.auto_check.as_state_flow()
    }

    /// Turns the automatic checks on or off (kept).
    ///
    /// Kotlin: `setAutoCheck(on: Boolean)`
    pub fn set_auto_check(&self, on: bool) {
        self.0.auto_check.set_value(on);
        if let Some(s) = self.0.saved.borrow_mut().as_mut() {
            s.auto_check = on;
        }
        if let Some(scope) = &self.0.scope {
            let store = self.0.store.clone();
            scope.launch(async move { store.set_auto_check(on).await });
        }
    }

    /// How this copy was installed (told on a worker as the manager was made: waited for here if it isn't yet).
    ///
    /// Kotlin: `installKind: InstallKind`
    pub fn install_kind(&self) -> InstallKind {
        self.0.detection.wait().kind.clone()
    }

    /// Whether this copy updates itself (else its updates are the release page's, or its store's).
    ///
    /// Kotlin: `canInstall: Boolean`
    pub fn can_install(&self) -> bool {
        self.is_supported() && self.installer().is_some()
    }

    /// A check shown as it runs (`Checking`, then `UpToDate`, `Available` or `Failed`): the card's "Check". Ignored
    /// while one runs or an update is under way.
    ///
    /// Kotlin: `checkForUpdate()`
    pub fn check_for_update(&self) {
        self.launch_check(false);
    }

    /// The newest release and what this copy would do with it (Play's `appUpdateInfo`): a check that shows nothing
    /// while it runs (its failure given here, the state left as it was); one running is waited for; an update
    /// under way gives its release (`DeveloperTriggeredUpdateInProgress`).
    ///
    /// Kotlin: `suspend fun requestAppUpdateInfo(): AppUpdateInfo`
    pub async fn request_app_update_info(&self) -> Result<AppUpdateInfo, UpdateError> {
        let state = self.0.state.value();
        if state.is_busy()
            && !matches!(state, AppUpdateState::Checking)
            && let Some(info) = state.info()
        {
            let mut info = info.clone();
            info.update_availability = UpdateAvailability::DeveloperTriggeredUpdateInProgress;
            return Ok(info);
        }
        let before = self.0.checks.value();
        if !self.0.checking.get() && !self.launch_check(true) {
            return Err(UpdateError::Cancelled);
        }
        self.0.checks.as_flow().filter(move |n| *n != before).first().await;
        self.0.last_result.borrow().clone().unwrap_or(Err(UpdateError::Cancelled))
    }

    /// Downloads and verifies the update (Play's `startUpdateFlow`): `Available` (or a failure of it) to
    /// `Downloading`, `Verifying`, `Downloaded`. A copy that doesn't install itself opens the release page instead.
    ///
    /// Kotlin: `startUpdate()`
    pub fn start_update(&self) {
        self.download_update(false);
    }

    /// The download (`then_install`: and the install once it is there).
    fn download_update(&self, then_install: bool) {
        let info = match self.0.state.value() {
            AppUpdateState::Available(info) => info,
            AppUpdateState::Failed { info: Some(info), .. }
                if info.update_availability == UpdateAvailability::UpdateAvailable =>
            {
                info
            }
            _ => return,
        };
        if self.0.work.borrow().as_ref().is_some_and(Job::is_active) {
            return;
        }
        let Some((detected, installer)) = self.installer().filter(|_| self.is_supported()) else {
            self.open_release_page();
            return;
        };
        let Some(scope) = &self.0.scope else { return };
        let me = self.clone();
        let job = scope.launch(async move {
            let result = me.fetch(&info, &detected, &*installer).await;
            match result {
                Ok(file) => {
                    *me.0.downloaded.borrow_mut() = file;
                    me.set_state(AppUpdateState::Downloaded(info));
                    // (this job ends here: the install is a job of its own, launched after it)
                    if then_install && let Some(scope) = &me.0.scope {
                        let again = me.clone();
                        scope.launch(async move { again.complete_update() });
                    }
                }
                Err(error) => me.set_state(AppUpdateState::Failed { info: Some(info), error }),
            }
        });
        *self.0.work.borrow_mut() = Some(job);
    }

    /// The update's file: SHA256SUMS (and its signature) checked, then the file downloaded against its line. None
    /// for an install that fetches the update itself.
    async fn fetch(
        &self,
        info: &AppUpdateInfo,
        detected: &Detected,
        installer: &dyn Installer,
    ) -> Result<Option<(PathBuf, [u8; 32])>, UpdateError> {
        self.ready().await;
        if !installer.uses_asset(detected) {
            return Ok(None);
        }
        let client = self.0.client.as_ref().ok_or_else(|| self.no_repository())?;
        let config = &self.0.config;
        let asset = assets::select(&info.assets, detected, &self.0.arch, &config.package, &info.available_version)
            .map_err(UpdateError::BadRelease)?
            .ok_or(UpdateError::NoAsset)?
            .clone();
        let total = asset.size;
        self.set_state(AppUpdateState::Downloading {
            info: info.clone(),
            bytes_downloaded: 0,
            total_bytes_to_download: total,
        });
        let find = |name: &str| info.assets.iter().find(|a| a.name == name);
        let sums_asset = find(SUMS).ok_or(UpdateError::NoChecksum)?;
        let signature_asset = find(SIGNATURE);
        let key = config.public_key.as_deref();
        if key.is_some() && signature_asset.is_none() {
            return Err(UpdateError::NoSignature);
        }
        let sums_bytes = client.small_file(sums_asset, SUMS_LIMIT).await?;
        let signature = match (key, signature_asset) {
            (Some(_), Some(asset)) => Some(client.small_file(asset, SIGNATURE_LIMIT).await?),
            _ => None,
        };
        let sums = sums::verified(&sums_bytes, signature.as_deref(), key)?;
        let expected = *sums.get(&asset.name).ok_or(UpdateError::NoChecksum)?;
        let dir = self.0.updates_dir.clone().ok_or_else(|| UpdateError::NotWritable(PathBuf::new()))?;
        let progress = |n: u64| {
            self.set_state(AppUpdateState::Downloading {
                info: info.clone(),
                bytes_downloaded: n,
                total_bytes_to_download: total,
            })
        };
        let verifying = || self.set_state(AppUpdateState::Verifying(info.clone()));
        let file = download(client.http(), &asset, expected, &dir, &progress, &verifying).await?;
        Ok(Some((file, expected)))
    }

    /// Installs the downloaded update (Play's `completeUpdate`): `Installing`, then on the desktop
    /// `RestartRequired` — never a restart by itself: the app calls [`restart`](Self::restart) when it decides.
    ///
    /// Kotlin: `completeUpdate()`
    pub fn complete_update(&self) {
        let AppUpdateState::Downloaded(info) = self.0.state.value() else { return };
        if self.0.work.borrow().as_ref().is_some_and(Job::is_active) {
            return;
        }
        let Some((detected, installer)) = self.installer() else { return };
        let Some(scope) = &self.0.scope else { return };
        let me = self.clone();
        let job = scope.launch(async move {
            me.set_state(AppUpdateState::Installing(info.clone()));
            me.0.store.set_installing(Some(&info.available_version)).await;
            let state = me.clone();
            let events = InstallEvents { set: Rc::new(move |s| state.set_state(s)) };
            let (file, sha256) = me.0.downloaded.borrow_mut().take().unzip();
            let job = InstallJob {
                file,
                sha256,
                info: info.clone(),
                detected,
                config: me.0.config.clone(),
                staging: me.0.updates_dir.clone().unwrap_or_default(),
                args: me.0.args.clone(),
            };
            match installer.install(job, events).await {
                Ok(Installed::Restart(restart)) => {
                    *me.0.restart.borrow_mut() = Some(restart);
                    me.set_state(AppUpdateState::RestartRequired { version: info.available_version.clone() });
                }
                Ok(Installed::BySystem) => {}
                Ok(Installed::HandedToSystem) => me.set_state(AppUpdateState::InstallingBySystem(info)),
                Err(error) => {
                    me.0.store.set_installing(None).await;
                    me.set_state(AppUpdateState::Failed { info: Some(info), error });
                }
            }
        });
        *self.0.work.borrow_mut() = Some(job);
    }

    /// [`start_update`](Self::start_update), and once downloaded [`complete_update`](Self::complete_update): one
    /// button's ("Update").
    ///
    /// Kotlin: `update()`
    pub fn update(&self) {
        match self.0.state.value() {
            AppUpdateState::Downloaded(_) => self.complete_update(),
            _ => self.download_update(true),
        }
    }

    /// The new version started and this one quit (state `RestartRequired` only): the app decides when — from the
    /// card's "Restart", or when no copy runs and nothing is unsaved. Quitting normally is fine too: the next launch
    /// is the new version.
    ///
    /// Kotlin: `restart()`
    pub fn restart(&self) {
        let AppUpdateState::RestartRequired { .. } = self.0.state.value() else { return };
        let Some(plan) = self.0.restart.borrow_mut().take() else { return };
        self.set_state(AppUpdateState::Restarting);
        let started = match plan {
            Restart::Program { program, args } => {
                crate::restart::start(&program, &args).map_err(|e| format!("{}: {e}", program.display()))
            }
            Restart::Own(start) => start(),
        };
        match started {
            Ok(()) => (self.0.exit)(),
            Err(message) => self.set_state(AppUpdateState::Failed {
                info: None,
                error: UpdateError::InstallFailed { code: None, message },
            }),
        }
    }

    /// Stops a download (back to `Available`); an install's privileged step isn't stopped.
    ///
    /// Kotlin: `cancel()`
    pub fn cancel(&self) {
        let info = match self.0.state.value() {
            AppUpdateState::Downloading { info, .. } | AppUpdateState::Verifying(info) => info,
            _ => return,
        };
        if let Some(job) = self.0.work.borrow_mut().take() {
            job.cancel();
        }
        self.set_state(AppUpdateState::Available(info));
    }

    /// Opens the release's page (the repository's releases where no release is known); for a store's copy (Android:
    /// installed by Play, F-Droid …) that store's page of the app, its updates being the store's.
    ///
    /// Kotlin: `openReleasePage()`
    pub fn open_release_page(&self) {
        let page = self
            .0
            .state
            .value()
            .info()
            .map(|i| i.release_page.clone())
            .or_else(|| self.0.release.borrow().as_ref().map(|r| r.page.clone()))
            .unwrap_or_else(|| self.0.config.releases_page());
        if let Some(open) = &self.0.open {
            open(page);
            return;
        }
        // (a store's copy: its updates are that store's, whose page of the app is opened instead)
        if self.0.detection.get().is_some_and(crate::install::hand_off) {
            return;
        }
        if let Some(scope) = &self.0.scope {
            scope.launch(async move {
                if let Err(e) = kompoz_ui::shell::open_uri_for_result(page.clone()).await {
                    kompoz_platform_sys::system::log(&format!("kompoz-updater: {page}: {e}"));
                }
            });
        }
    }

    /// The update's results as they come (Play KTX's `requestUpdateFlow`): a check asked for where none ran yet,
    /// then `NotAvailable`, `Available` (once for each version: a notice's), `InProgress`, `Downloaded`.
    ///
    /// Kotlin: `requestUpdateFlow(): Flow<AppUpdateResult>`
    pub fn request_update_flow(&self) -> Flow<AppUpdateResult> {
        let me = self.clone();
        let states = self.0.state.as_flow();
        let results = states.transform(move |state, emit| {
            let me = me.clone();
            async move {
                let result = match state {
                    AppUpdateState::Idle | AppUpdateState::Checking | AppUpdateState::Failed { .. } => return,
                    AppUpdateState::UpToDate { .. } | AppUpdateState::Installed { .. } => AppUpdateResult::NotAvailable,
                    AppUpdateState::Available(info) => {
                        let saved = me.saved().await;
                        if saved.announced.as_deref() == Some(info.available_version.as_str()) {
                            return;
                        }
                        if let Some(s) = me.0.saved.borrow_mut().as_mut() {
                            s.announced = Some(info.available_version.clone());
                        }
                        me.0.store.set_announced(&info.available_version).await;
                        AppUpdateResult::Available(info)
                    }
                    AppUpdateState::Downloaded(info) => AppUpdateResult::Downloaded(info),
                    other => AppUpdateResult::InProgress(other),
                };
                emit.emit(result).await;
            }
        });
        let me = self.clone();
        flow(move |emit| {
            let (me, results) = (me.clone(), results.clone());
            async move {
                if matches!(me.0.state.value(), AppUpdateState::Idle) {
                    me.launch_check(true);
                }
                results.collect_async(move |r| emit.emit(r)).await;
            }
        })
    }

    // ---- the check ----

    fn no_repository(&self) -> UpdateError {
        UpdateError::BadRelease(format!("the repository {:?} isn't `owner/repo`", self.0.config.repository))
    }

    /// A check launched (`silent`: no `Checking` shown, its failure leaving the state); false where one runs, an
    /// update is under way, or nothing can run here.
    fn launch_check(&self, silent: bool) -> bool {
        if self.0.checking.get() || self.0.state.value().is_busy() || !self.is_supported() {
            return false;
        }
        let Some(scope) = &self.0.scope else { return false };
        self.0.checking.set(true);
        if !silent {
            self.set_state(AppUpdateState::Checking);
        }
        let me = self.clone();
        scope.launch(async move {
            /// The check's end, however it ends (cancelled too): not checking, its waiters told.
            struct End(AppUpdateManager);
            impl Drop for End {
                fn drop(&mut self) {
                    let inner = &self.0.0;
                    inner.checking.set(false);
                    if matches!(inner.state.value(), AppUpdateState::Checking) {
                        self.0.set_state(AppUpdateState::Idle);
                    }
                    inner.checks.update(|n| n + 1);
                }
            }
            let _end = End(me.clone());
            let result = me.check(silent).await;
            *me.0.last_result.borrow_mut() = Some(result);
        });
        true
    }

    /// The check: the release asked for, compared with this version, the state set.
    async fn check(&self, silent: bool) -> Result<AppUpdateInfo, UpdateError> {
        let result = self.release_info().await;
        // (an update started meanwhile from the earlier state: its own)
        let current = self.0.state.value();
        let replaceable = !current.is_busy() || matches!(current, AppUpdateState::Checking);
        match &result {
            Ok(info) if replaceable => self.set_state(match info.update_availability {
                UpdateAvailability::UpdateAvailable => AppUpdateState::Available(info.clone()),
                _ => AppUpdateState::UpToDate { checked_at: SystemTime::now() },
            }),
            Err(error) if replaceable && !silent => {
                self.set_state(AppUpdateState::Failed { info: None, error: error.clone() })
            }
            Err(error) => kompoz_platform_sys::system::log(&format!("kompoz-updater: the check: {error}")),
            Ok(_) => {}
        }
        result
    }

    async fn release_info(&self) -> Result<AppUpdateInfo, UpdateError> {
        let client = self.0.client.clone().ok_or_else(|| self.no_repository())?;
        let current = self.0.version.clone().map_err(UpdateError::BadRelease)?;
        self.ready().await;
        let saved = self.saved().await;
        let detected = self.detected().await;
        if self.0.release.borrow().is_none() && saved.etag.is_some() {
            let kept = self.answer_kept().await;
            *self.0.release.borrow_mut() = kept;
        }
        let etag = saved.etag.filter(|_| self.0.release.borrow().is_some());
        let release = match client.latest(etag.as_deref()).await? {
            Answer::Fresh { release, etag, body } => {
                let release = *release;
                if let Some(dir) = self.0.updates_dir.clone() {
                    kompoz_coroutines::with_background(move || {
                        let _ = std::fs::create_dir_all(&dir);
                        let _ = std::fs::write(dir.join(ANSWER_FILE), body);
                    })
                    .await;
                }
                self.remember_check(etag).await;
                release
            }
            Answer::NotModified => {
                self.remember_check(saved_etag(&self.0.saved)).await;
                self.0
                    .release
                    .borrow()
                    .clone()
                    .ok_or_else(|| UpdateError::BadRelease("a 304 with nothing kept".into()))?
            }
        };
        *self.0.release.borrow_mut() = Some(release.clone());
        Ok(self.info_of(&release, &current, &detected))
    }

    /// A check done now, its answer's ETag kept.
    async fn remember_check(&self, etag: Option<String>) {
        let now = SystemTime::now();
        if let Some(s) = self.0.saved.borrow_mut().as_mut() {
            s.last_check = Some(now);
            s.etag = etag.clone();
        }
        self.0.store.set_checked(now, etag).await;
    }

    /// The last answer's release, as it was kept.
    async fn answer_kept(&self) -> Option<Release> {
        let path = self.0.updates_dir.as_ref()?.join(ANSWER_FILE);
        let body = kompoz_coroutines::with_background(move || std::fs::read(path).ok()).await?;
        let (owner, repo) = self.0.config.owner_repo()?;
        crate::release::parse_answer(&body, self.0.config.prereleases, owner, repo).ok()
    }

    /// What this copy would do with `release`.
    fn info_of(&self, release: &Release, current: &Version, detected: &Detected) -> AppUpdateInfo {
        let newer = release.version > *current;
        let install_assets: Vec<ReleaseAsset> = match (newer, (self.0.installer_for)(detected)) {
            (true, Some(installer)) if installer.uses_asset(detected) => {
                let config = &self.0.config;
                match assets::select(
                    &release.assets,
                    detected,
                    &self.0.arch,
                    &config.package,
                    &release.version.to_string(),
                ) {
                    Ok(Some(asset)) => vec![asset.clone()],
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        };
        AppUpdateInfo {
            update_availability: if newer {
                UpdateAvailability::UpdateAvailable
            } else {
                UpdateAvailability::UpdateNotAvailable
            },
            available_version: release.version.to_string(),
            tag: release.tag.clone(),
            prerelease: release.prerelease,
            published_at: release.published_at.clone(),
            release_notes: release.notes.clone(),
            release_page: release.page.clone(),
            assets: release.assets.clone(),
            total_bytes_to_download: install_assets.iter().map(|a| a.size).sum(),
            install_assets,
        }
    }
}

fn saved_etag(saved: &RefCell<Option<Saved>>) -> Option<String> {
    saved.borrow().as_ref().and_then(|s| s.etag.clone())
}

/// What earlier updates left in the updates' folder (partial and finished downloads) removed; the last answer kept.
fn clean_updates(dir: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        if entry.file_name() == ANSWER_FILE {
            continue;
        }
        let path = entry.path();
        let _ = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
    }
}
