//! `AppUpdateCard` headless (`KompozTestRule`, on the tests' UI thread) against a fake manager — a deb copy on a fake
//! root, GitHub and the release's files from `MockEngine`, its settings in a store of the test's own, its install a
//! fake one: every state's texts and buttons, in English and Turkish (and English for a language without its own
//! texts); the buttons driving the manager (check, update, restart, the release page, the switch); its accessibility
//! (roles, the switch's state, the live status line, the progress, the notes' state, touch targets); what it draws.

use super::texts::{clock_time, size_text};
use crate::install::{InstallEvents, InstallJob, Installed, Installer};
use crate::kind::tests::Fake;
use crate::kind::{Detected, Os};
use crate::release::tests::release_json;
use crate::restart::Restart;
use crate::state::Parts;
use crate::store::Store;
use crate::*;
use kompoz_crypto::sha256::sha256;
use kompoz_http::engine::{respond, respond_ok};
use kompoz_http::{Headers, HttpRequestData, HttpStatusCode, LocalBoxFuture, MockEngine};
use kompoz_runtime::{KompozitionLocalProvider, kompozable_lambda};
use kompoz_test::{
    KompozTestRule, SemanticsMatcher, has_click_action, has_role, has_text, is_toggleable, on_the_ui_thread,
};
use kompoz_ui::semantics::{LiveRegionMode, ProgressBarRangeInfo, Role, SemanticsProperties};
use kompoz_ui::strings::{LocalStrings, Strings};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

const DEB: &str = "raf-0.2.0-linux-x86_64.deb";
const PACKAGE: &[u8] = b"the new deb's bytes";
const PAGE: &str = "https://github.com/kasimtmc/Raf/releases/tag/v0.2.0";

/// An install of the test's: the new version "in place", its restart a program that does nothing; `handed`: the
/// update handed to the software center instead (a Flatpak bundle's).
#[derive(Clone, Copy)]
struct FakeInstaller {
    handed: bool,
}

impl Installer for FakeInstaller {
    fn install(&self, _: InstallJob, _: InstallEvents) -> LocalBoxFuture<'static, Result<Installed, UpdateError>> {
        let handed = self.handed;
        Box::pin(async move {
            if handed {
                return Ok(Installed::HandedToSystem);
            }
            // (this test program again, running only `a_restarted_program`, which does nothing: the same on every
            // system, no shell)
            Ok(Installed::Restart(Restart::Program {
                program: std::env::current_exe().unwrap(),
                args: vec!["--ignored".into(), "--exact".into(), "ui::tests::a_restarted_program".into()],
            }))
        })
    }
}

/// (What the card's restart starts as the new version: nothing.)
#[test]
#[ignore = "the restarted program of card_buttons"]
fn a_restarted_program() {}

/// The fake manager and what it was asked to do.
struct World {
    manager: AppUpdateManager,
    exits: Rc<RefCell<u32>>,
    opened: Rc<RefCell<Vec<String>>>,
    dir: PathBuf,
    _fake: Arc<Fake>,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A manager of Raf 0.1.0 (made after the rule: its host's dispatcher is the main one), its GitHub serving v0.2.0
/// with its deb and SHA256SUMS; `installs`: whether the copy installs itself.
fn world(name: &str, installs: bool) -> World {
    world_of(name, installs.then_some(FakeInstaller { handed: false }))
}

/// The same with the install `installer` (none: the copy doesn't install itself).
fn world_of(name: &str, installer: Option<FakeInstaller>) -> World {
    let fake = Fake::new(Os::Linux, &format!("card-{name}")).program("/usr/lib/raf/raf");
    fake.write("/var/lib/dpkg/info/raf.list", "/usr/lib/raf/raf\n");
    let dir = std::env::temp_dir().join(format!("kompoz-updater-card-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("settings.preferences_pb");
    let store = Store::of(kompoz_datastore::PreferenceDataStoreFactory::create(None, Vec::new(), move || file.clone()));
    let sums = format!("{}  {DEB}\n", crate::sums::hex(&sha256(PACKAGE)));
    let mut files: HashMap<String, Vec<u8>> = HashMap::new();
    files.insert(DEB.into(), PACKAGE.to_vec());
    files.insert("SHA256SUMS".into(), sums.clone().into_bytes());
    let answer =
        release_json("v0.2.0", false, false, &[(DEB, PACKAGE.len() as u64), ("SHA256SUMS", sums.len() as u64)]);
    let files = Arc::new(Mutex::new(files));
    let engine = MockEngine::new(move |request: HttpRequestData| {
        let (files, answer) = (files.clone(), answer.clone());
        async move {
            let url = request.url.to_string();
            if url == "https://api.github.com/repos/kasimtmc/Raf/releases/latest" {
                return Ok(respond(answer, HttpStatusCode::OK, Headers::empty()));
            }
            let name = url.rsplit('/').next().unwrap_or_default().to_string();
            match files.lock().unwrap().get(&name) {
                Some(bytes) => Ok(respond_ok(bytes.clone())),
                None => Ok(respond(Vec::new(), HttpStatusCode::NotFound, Headers::empty())),
            }
        }
    });
    let installer_for: Rc<dyn Fn(&Detected) -> Option<Rc<dyn Installer>>> =
        Rc::new(move |_| installer.map(|i| Rc::new(i) as Rc<dyn Installer>));
    let (exits, opened): (Rc<RefCell<u32>>, Rc<RefCell<Vec<String>>>) = (Rc::default(), Rc::default());
    let (e, o) = (exits.clone(), opened.clone());
    let fake = Arc::new(fake);
    let manager = AppUpdateManager::with_parts(
        AppUpdateConfig {
            repository: "kasimtmc/Raf".into(),
            current_version: "0.1.0".into(),
            package: "raf".into(),
            app_name: "Raf".into(),
            ..Default::default()
        },
        Parts {
            environment: fake.clone(),
            engine: Some(Arc::new(engine)),
            store,
            updates_dir: Some(dir.join("updates")),
            installer_for,
            exit: Rc::new(move || *e.borrow_mut() += 1),
            open: Some(Rc::new(move |page| o.borrow_mut().push(page))),
            args: Vec::new(),
            arch: "x86_64".into(),
            schedule: false,
        },
    );
    World { manager, exits, opened, dir, _fake: fake }
}

/// The card of `manager` in `language`'s texts.
fn card(rule: &KompozTestRule, manager: &AppUpdateManager, language: &str) {
    let (manager, strings) = (manager.clone(), Strings::for_language(language));
    rule.set_content(kompozable_lambda!(move || {
        KompozitionLocalProvider(
            &[LocalAppUpdateManager.provides(manager.clone()), LocalStrings.provides(strings.clone())],
            || AppUpdateCard(),
        );
    }));
}

/// Waits (the rule idle between real sleeps, the manager's work on the workers) until `done`, 30 s at most.
fn wait(rule: &KompozTestRule, what: &str, done: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        rule.wait_for_idle();
        if done() {
            return;
        }
        assert!(Instant::now() < end, "never: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn info() -> AppUpdateInfo {
    let asset = ReleaseAsset {
        name: DEB.into(),
        url: format!("https://github.com/kasimtmc/Raf/releases/download/v0.2.0/{DEB}"),
        size: 40_000_000,
        content_type: "application/vnd.debian.binary-package".into(),
    };
    AppUpdateInfo {
        update_availability: UpdateAvailability::UpdateAvailable,
        available_version: "0.2.0".into(),
        tag: "v0.2.0".into(),
        prerelease: false,
        published_at: "2026-12-01T10:05:00Z".into(),
        release_notes: "- Faster search\n- Folders kept".into(),
        release_page: PAGE.into(),
        assets: vec![asset.clone()],
        install_assets: vec![asset],
        total_bytes_to_download: 40_000_000,
    }
}

fn downloading(bytes: u64) -> AppUpdateState {
    AppUpdateState::Downloading { info: info(), bytes_downloaded: bytes, total_bytes_to_download: 40_000_000 }
}

/// Shows `state` and waits for it.
fn show(rule: &KompozTestRule, w: &World, state: AppUpdateState) {
    w.manager.set_state(state);
    rule.wait_for_idle();
}

fn shown(rule: &KompozTestRule, text: &str) -> bool {
    rule.on_node_with_text(text).exists()
}

/// Whether the button with `text` is there (a node with that text and a click action).
fn button(rule: &KompozTestRule, text: &str) -> bool {
    rule.on_all_nodes_with(has_text(text, false, false).and(has_click_action()), false).fetch_semantics_nodes().len()
        == 1
}

fn the_card_shows_each_state() {
    let rule = KompozTestRule::empty();
    let w = world("states", true);
    card(&rule, &w.manager, "en");
    wait(&rule, "started", || w.manager.loaded());
    assert!(shown(&rule, "Raf 0.1.0") && button(&rule, "Check") && shown(&rule, "Check for updates automatically"));
    assert!(!button(&rule, "Update") && !button(&rule, "Restart"), "nothing asked for before a check");

    show(&rule, &w, AppUpdateState::Checking);
    assert!(shown(&rule, "Checking…"));
    rule.on_node_with_text("Check").assert_is_not_enabled();

    show(&rule, &w, AppUpdateState::UpToDate { checked_at: SystemTime::now() });
    assert!(shown(&rule, "Raf is up to date"));
    rule.on_node_with_text("Check").assert_is_enabled();

    show(&rule, &w, AppUpdateState::Available(info()));
    assert!(shown(&rule, "Raf 0.2.0 is out") && button(&rule, "Update") && button(&rule, "Release notes"));
    assert!(!shown(&rule, "- Faster search\n- Folders kept"), "the notes folded");
    rule.on_node_with_text("Release notes").perform_click();
    rule.wait_for_idle();
    assert!(shown(&rule, "- Faster search\n- Folders kept"), "the notes unfolded");

    show(&rule, &w, downloading(12_000_000));
    assert!(shown(&rule, "Downloading · 12 MB / 40 MB") && button(&rule, "Cancel") && !button(&rule, "Update"));
    rule.on_node_with_text("Check").assert_is_not_enabled();

    show(&rule, &w, AppUpdateState::Verifying(info()));
    assert!(shown(&rule, "Verifying…") && button(&rule, "Cancel"));

    show(&rule, &w, AppUpdateState::Downloaded(info()));
    assert!(shown(&rule, "Raf 0.2.0 is downloaded") && button(&rule, "Update"));

    show(&rule, &w, AppUpdateState::Installing(info()));
    assert!(shown(&rule, "Installing…") && !button(&rule, "Cancel") && !button(&rule, "Update"));

    show(&rule, &w, AppUpdateState::RequiresPermission(info()));
    assert!(shown(&rule, "Allow Raf to install apps, then come back"));

    show(&rule, &w, AppUpdateState::PendingUserAction(info()));
    assert!(shown(&rule, "Confirm the install"));

    // A Flatpak bundle handed to the software center: its own text, nothing to press, no check meanwhile.
    show(&rule, &w, AppUpdateState::InstallingBySystem(info()));
    assert!(shown(&rule, "Finish the update in the software center: the new version starts next time"));
    assert!(!button(&rule, "Update") && !button(&rule, "Restart") && !button(&rule, "Cancel"));
    rule.on_node_with_text("Check").assert_is_not_enabled();

    show(&rule, &w, AppUpdateState::RestartRequired { version: "0.2.0".into() });
    assert!(shown(&rule, "Raf 0.2.0 is installed: restart to use it") && button(&rule, "Restart"));
    rule.on_node_with_text("Check").assert_is_not_enabled();

    show(&rule, &w, AppUpdateState::Restarting);
    assert!(shown(&rule, "Restarting…") && !button(&rule, "Restart"));

    show(&rule, &w, AppUpdateState::Installed { version: "0.2.0".into() });
    assert!(shown(&rule, "Updated to Raf 0.2.0"));

    // The same words for a card of the app's own.
    let (manager, said) = (w.manager.clone(), Rc::new(RefCell::new(None)));
    let s2 = said.clone();
    let own = KompozTestRule::empty();
    own.set_content(kompozable_lambda!(move || {
        *s2.borrow_mut() = Some(app_update_status(state = remember_app_update_state(manager = manager.clone())));
    }));
    assert_eq!(*said.borrow(), Some(Some("Updated to Raf 0.2.0".to_string())));
    drop(own);

    // A failure: its text, the release page.
    show(
        &rule,
        &w,
        AppUpdateState::Failed { info: Some(info()), error: UpdateError::ChecksumMismatch { file: DEB.into() } },
    );
    assert!(shown(&rule, "The download is damaged") && button(&rule, "Open the release page"));
    rule.on_node_with_text("Open the release page").perform_click();
    assert_eq!(*w.opened.borrow(), [PAGE]);

    // Each failure says its own.
    let reset = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let errors = [
        (
            UpdateError::Http(kompoz_http::HttpException::ConnectTimeout),
            "GitHub can't be reached: check the connection and try again".to_string(),
        ),
        (
            UpdateError::RateLimited { reset_at: Some(reset) },
            format!("GitHub's limit for checks was reached: try again after {}", clock_time(reset)),
        ),
        (UpdateError::RateLimited { reset_at: None }, "GitHub's limit for checks was reached: try again later".into()),
        (UpdateError::NoRelease, "No release was found".into()),
        (UpdateError::BadRelease("two files".into()), "The release can't be used".into()),
        (UpdateError::NoAsset, "The release has no file for this install".into()),
        (UpdateError::NoChecksum, "The release has no checksum for its file: it wasn't installed".into()),
        (UpdateError::NoSignature, "The release isn't signed: it wasn't installed".into()),
        (UpdateError::BadSignature, "The release's signature doesn't match: it wasn't installed".into()),
        (UpdateError::NotWritable("/opt/raf".into()), "The app's folder can't be written to".into()),
        (UpdateError::NoPolkit, "No password prompt can be shown (polkit)".into()),
        (UpdateError::NotAuthorized, "Permission wasn't given".into()),
        (UpdateError::InstallFailed { code: Some(1), message: "dpkg".into() }, "The install failed".into()),
        (UpdateError::Aborted, "The install was stopped".into()),
        (UpdateError::ConflictingSignature, "The update is signed with another key".into()),
        (UpdateError::Incompatible, "The update isn't for this device".into()),
        (UpdateError::Storage, "There's no room for the update".into()),
        (UpdateError::Blocked, "The install was blocked".into()),
        (UpdateError::Invalid, "The update's package is damaged".into()),
        (UpdateError::Cancelled, "Cancelled".into()),
    ];
    for (error, said) in errors {
        show(&rule, &w, AppUpdateState::Failed { info: None, error: error.clone() });
        assert!(shown(&rule, &said), "{error:?}: {said}");
        assert!(button(&rule, "Open the release page"));
    }
}

fn the_cards_buttons_drive_the_manager() {
    let rule = KompozTestRule::empty();
    let w = world("drive", true);
    card(&rule, &w.manager, "en");
    wait(&rule, "started", || w.manager.loaded());
    // Check: the release found.
    rule.on_node_with_text("Check").perform_click();
    wait(&rule, "Available", || shown(&rule, "Raf 0.2.0 is out"));
    // Update: downloaded, verified, installed; no restart by itself.
    rule.on_node_with_text("Update").perform_click();
    wait(&rule, "RestartRequired", || shown(&rule, "Raf 0.2.0 is installed: restart to use it"));
    assert_eq!(*w.exits.borrow(), 0, "no restart by itself");
    // Restart: the app's decision, from the card.
    rule.on_node_with_text("Restart").perform_click();
    rule.wait_for_idle();
    assert_eq!(*w.exits.borrow(), 1);
    assert_eq!(w.manager.state().value(), AppUpdateState::Restarting);

    // The switch: the automatic checks off, kept by the manager.
    assert!(w.manager.auto_check().value());
    rule.on_node(is_toggleable()).assert_is_on().perform_click();
    rule.wait_for_idle();
    assert!(!w.manager.auto_check().value());
    rule.on_node(is_toggleable()).assert_is_off();

    // A Flatpak bundle: handed to the software center, which finishes it; nothing restarts.
    let rule = KompozTestRule::empty();
    let w = world_of("handed", Some(FakeInstaller { handed: true }));
    card(&rule, &w.manager, "en");
    wait(&rule, "started", || w.manager.loaded());
    rule.on_node_with_text("Check").perform_click();
    wait(&rule, "Available", || shown(&rule, "Raf 0.2.0 is out"));
    rule.on_node_with_text("Update").perform_click();
    wait(&rule, "InstallingBySystem", || {
        shown(&rule, "Finish the update in the software center: the new version starts next time")
    });
    assert!(matches!(w.manager.state().value(), AppUpdateState::InstallingBySystem(_)));
    assert!(!button(&rule, "Restart") && *w.exits.borrow() == 0);

    // A copy that doesn't install itself: its "Update" is the release page.
    let rule = KompozTestRule::empty();
    let w = world("page", false);
    card(&rule, &w.manager, "en");
    wait(&rule, "started", || w.manager.loaded());
    rule.on_node_with_text("Check").perform_click();
    wait(&rule, "Available", || shown(&rule, "Raf 0.2.0 is out"));
    assert!(!button(&rule, "Update"));
    rule.on_node_with_text("Open the release page").perform_click();
    rule.wait_for_idle();
    assert_eq!(*w.opened.borrow(), [PAGE]);
    assert_eq!(*w.exits.borrow(), 0);
}

fn the_card_speaks_turkish() {
    let rule = KompozTestRule::empty();
    let w = world("turkish", true);
    card(&rule, &w.manager, "tr_TR.UTF-8");
    wait(&rule, "started", || w.manager.loaded());
    assert!(shown(&rule, "Raf 0.1.0") && button(&rule, "Denetle"));
    assert!(shown(&rule, "Güncellemeleri kendiliğinden denetle"));
    show(&rule, &w, AppUpdateState::Checking);
    assert!(shown(&rule, "Denetleniyor…"));
    show(&rule, &w, AppUpdateState::UpToDate { checked_at: SystemTime::now() });
    assert!(shown(&rule, "Raf güncel"));
    show(&rule, &w, AppUpdateState::Available(info()));
    assert!(shown(&rule, "Raf 0.2.0 çıktı") && button(&rule, "Güncelle") && button(&rule, "Sürüm notları"));
    show(&rule, &w, downloading(1_500_000));
    assert!(shown(&rule, "İndiriliyor · 1,5 MB / 40 MB") && button(&rule, "İptal"));
    show(&rule, &w, AppUpdateState::Verifying(info()));
    assert!(shown(&rule, "Doğrulanıyor…"));
    show(&rule, &w, AppUpdateState::Installing(info()));
    assert!(shown(&rule, "Kuruluyor…"));
    show(&rule, &w, AppUpdateState::InstallingBySystem(info()));
    assert!(shown(&rule, "Güncellemeyi yazılım merkezinde tamamlayın: yeni sürüm bir sonraki açılışta başlar"));
    show(&rule, &w, AppUpdateState::RequiresPermission(info()));
    assert!(shown(&rule, "Raf'a uygulama yükleme izni verin, sonra geri dönün"));
    show(&rule, &w, AppUpdateState::RestartRequired { version: "0.2.0".into() });
    assert!(shown(&rule, "Raf 0.2.0 kuruldu: kullanmak için yeniden başlatın") && button(&rule, "Yeniden başlat"));
    show(&rule, &w, AppUpdateState::Failed { info: None, error: UpdateError::BadSignature });
    assert!(shown(&rule, "Sürümün imzası tutmuyor: kurulmadı") && button(&rule, "Sürüm sayfasını aç"));
    show(&rule, &w, AppUpdateState::Failed { info: None, error: UpdateError::NotAuthorized });
    assert!(shown(&rule, "İzin verilmedi"));

    // A language without the card's own texts: English (German's decimal separator is the framework's).
    let rule = KompozTestRule::empty();
    let w = world("german", true);
    card(&rule, &w.manager, "de-DE");
    wait(&rule, "started", || w.manager.loaded());
    show(&rule, &w, AppUpdateState::Available(info()));
    assert!(shown(&rule, "Raf 0.2.0 is out") && button(&rule, "Update") && button(&rule, "Check"));
}

fn the_card_is_accessible() {
    let rule = KompozTestRule::empty();
    let w = world("accessible", true);
    card(&rule, &w.manager, "en");
    wait(&rule, "started", || w.manager.loaded());
    show(&rule, &w, downloading(10_000_000));
    // Buttons are buttons.
    for label in ["Check", "Cancel", "Release notes"] {
        rule.on_node_with_text(label).assert(has_role(Role::Button)).assert_has_click_action();
    }
    // The switch: one control, labelled by its text, its state told.
    rule.on_node(is_toggleable())
        .assert(has_role(Role::Switch))
        .assert(has_text("Check for updates automatically", false, false))
        .assert_is_on();
    assert_eq!(rule.on_all_nodes_with(is_toggleable(), false).fetch_semantics_nodes().len(), 1, "one switch");
    // The status line is read out as it changes.
    rule.on_node_with_text("Downloading · 10 MB / 40 MB")
        .assert(SemanticsMatcher::expect_value(SemanticsProperties::LiveRegion, LiveRegionMode::Polite));
    // The download's progress, for accessibility services.
    rule.on_node(SemanticsMatcher::key_is_defined(SemanticsProperties::ProgressBarRangeInfo))
        .assert_range_info_equals(ProgressBarRangeInfo { current: 0.25, range: 0.0..=1.0, steps: 0 });
    // The notes' heading says whether they are shown.
    rule.on_node_with_text("Release notes")
        .assert(SemanticsMatcher::expect_value(SemanticsProperties::StateDescription, "Collapsed".to_string()));
    rule.on_node_with_text("Release notes").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("Release notes")
        .assert(SemanticsMatcher::expect_value(SemanticsProperties::StateDescription, "Expanded".to_string()));
    // Touch targets of 48 dp at least (density 1: px are dp).
    for node in [rule.on_node_with_text("Check"), rule.on_node_with_text("Cancel"), rule.on_node(is_toggleable())] {
        let bounds = node.get_touch_bounds_in_root();
        assert!(bounds.height() >= 48.0 && bounds.width() >= 48.0, "{bounds:?}");
    }
    // Verifying: no value known.
    show(&rule, &w, AppUpdateState::Verifying(info()));
    rule.on_node(SemanticsMatcher::key_is_defined(SemanticsProperties::ProgressBarRangeInfo))
        .assert_range_info_equals(ProgressBarRangeInfo::Indeterminate);
}

/// The harness has no pixels: what the card draws is recorded (its texts in order, the progress drawn).
fn the_card_draws_as_laid_out() {
    let rule = KompozTestRule::empty();
    let w = world("drawn", true);
    card(&rule, &w.manager, "en");
    wait(&rule, "started", || w.manager.loaded());
    show(&rule, &w, downloading(12_000_000));
    assert_eq!(
        rule.drawn_texts(),
        [
            "Raf 0.1.0",
            "Downloading · 12 MB / 40 MB",
            "Release notes",
            "Check",
            "Cancel",
            "Check for updates automatically"
        ]
    );
    // Laid out top to bottom: title, status, progress, notes, buttons, switch.
    let top = |text: &str| rule.on_node_with_text(text).get_bounds_in_root().top;
    let progress =
        rule.on_node(SemanticsMatcher::key_is_defined(SemanticsProperties::ProgressBarRangeInfo)).get_bounds_in_root();
    assert!(top("Raf 0.1.0") < top("Downloading · 12 MB / 40 MB"));
    assert!(top("Downloading · 12 MB / 40 MB") < progress.top && progress.bottom <= top("Release notes"));
    assert!(top("Release notes") < top("Check") && top("Check") == top("Cancel"));
    assert!(top("Cancel") < top("Check for updates automatically"));
    assert!(
        rule.on_node_with_text("Check").get_bounds_in_root().right
            < rule.on_node_with_text("Cancel").get_bounds_in_root().left
    );
}

#[test]
fn card_states() {
    on_the_ui_thread(the_card_shows_each_state);
}

#[test]
fn card_buttons() {
    on_the_ui_thread(the_cards_buttons_drive_the_manager);
}

#[test]
fn card_in_turkish() {
    on_the_ui_thread(the_card_speaks_turkish);
}

#[test]
fn card_accessibility() {
    on_the_ui_thread(the_card_is_accessible);
}

#[test]
fn card_drawn() {
    on_the_ui_thread(the_card_draws_as_laid_out);
}

#[test]
fn sizes_and_times_as_a_person_reads_them() {
    assert_eq!(size_text(0, "."), "0 B");
    assert_eq!(size_text(999, "."), "999 B");
    assert_eq!(size_text(1_500, "."), "1.5 kB");
    assert_eq!(size_text(1_500_000, ","), "1,5 MB");
    assert_eq!(size_text(12_340_000, "."), "12 MB");
    assert_eq!(size_text(999_600_000, "."), "1.0 GB");
    assert_eq!(size_text(40_000_000_000, "."), "40 GB");
    use kompoz_runtime::kt::TimeZone;
    TimeZone::set_default(Some(TimeZone::get_time_zone("GMT+3")));
    // (2027-01-15 08:00 UTC)
    let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    assert_eq!(clock_time(at), "11:00");
    TimeZone::set_default(None);
}
