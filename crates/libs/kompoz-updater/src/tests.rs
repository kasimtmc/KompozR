//! The manager end to end against `MockEngine` (GitHub's answers and the release's files, no network), on a fake
//! root, its settings in a store of the test's own, its install a fake one: checks and their failures, the ETag and
//! `304` (across launches too), SHA256SUMS and its signature present, missing, wrong, damaged, of another key, the
//! download's progress, cancel, a short and a long body, a wrong digest, no restart by itself and `restart()`, the
//! first start of a new version, the release page of a copy that doesn't install itself, the update flow's notice.

use crate::install::{InstallEvents, InstallJob, Installed, Installer};
use crate::kind::tests::Fake;
use crate::kind::{Detected, Os};
use crate::release::tests::release_json;
use crate::restart::Restart;
use crate::state::{Parts, first_delay};
use crate::store::Store;
use crate::sums::tests::{key, sign};
use crate::*;
use kompoz_coroutines::{CoroutineScope, Dispatcher};
use kompoz_crypto::sha256::sha256;
use kompoz_http::engine::{respond, respond_ok};
use kompoz_http::{ByteReadChannel, Headers, HttpRequestData, HttpStatusCode, LocalBoxFuture, MockEngine, headers_of};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

const DEB: &str = "raf-0.2.0-linux-x86_64.deb";
const LATEST: &str = "https://api.github.com/repos/kasimtmc/Raf/releases/latest";

/// What the mock GitHub serves.
#[derive(Default)]
struct Server {
    /// The answer of the API's URL: status, body, headers.
    api: HashMap<String, (u16, String, Vec<(String, String)>)>,
    /// The release's files by name.
    files: HashMap<String, Vec<u8>>,
    /// A file answered by a channel the test feeds.
    streamed: HashMap<String, Arc<dyn Fn() -> ByteReadChannel + Send + Sync>>,
    etag: Option<String>,
}

type Shared = Arc<Mutex<Server>>;

fn engine(server: &Shared) -> MockEngine {
    let server = server.clone();
    MockEngine::new(move |request: HttpRequestData| {
        let server = server.clone();
        async move {
            let url = request.url.to_string();
            let s = server.lock().unwrap();
            if let Some((status, body, headers)) = s.api.get(&url) {
                if let (Some(tag), Some(sent)) = (&s.etag, request.headers.get("If-None-Match"))
                    && tag == sent
                {
                    return Ok(respond(Vec::new(), HttpStatusCode::from_value(304), Headers::empty()));
                }
                let mut all: Vec<(String, String)> = headers.clone();
                if let Some(tag) = &s.etag {
                    all.push(("ETag".into(), tag.clone()));
                }
                return Ok(respond(body.clone(), HttpStatusCode::from_value(*status), headers_of(all)));
            }
            let name = url.rsplit('/').next().unwrap_or_default().to_string();
            if url.starts_with("https://github.com/kasimtmc/Raf/releases/download/") {
                if let Some(make) = s.streamed.get(&name) {
                    return Ok(respond_ok(make()));
                }
                if let Some(bytes) = s.files.get(&name) {
                    return Ok(respond_ok(bytes.clone()));
                }
            }
            Ok(respond(Vec::new(), HttpStatusCode::NotFound, Headers::empty()))
        }
    })
}

/// An install of the test's: told what it is given, then the new version "in place" with a restart of `restart`
/// (or its failure).
struct FakeInstaller {
    files: Rc<RefCell<Vec<Option<PathBuf>>>>,
    result: Rc<dyn Fn(&InstallJob) -> Result<Installed, UpdateError>>,
}

impl Installer for FakeInstaller {
    fn install(
        &self,
        job: InstallJob,
        events: InstallEvents,
    ) -> LocalBoxFuture<'static, Result<Installed, UpdateError>> {
        self.files.borrow_mut().push(job.file.clone());
        let result = (self.result)(&job);
        Box::pin(async move {
            // (as a privileged step: a wait on a worker)
            kompoz_coroutines::with_background(|| ()).await;
            let _ = &events;
            result
        })
    }
}

struct World {
    dispatcher: Dispatcher,
    server: Shared,
    engine: MockEngine,
    dir: PathBuf,
    store: Store,
    installed: Rc<RefCell<Vec<Option<PathBuf>>>>,
    exits: Rc<RefCell<u32>>,
    opened: Rc<RefCell<Vec<String>>>,
    _fake: Arc<Fake>,
}

fn config(version: &str, key: Option<String>) -> AppUpdateConfig {
    AppUpdateConfig {
        repository: "kasimtmc/Raf".into(),
        current_version: version.into(),
        package: "raf".into(),
        app_name: "Raf".into(),
        public_key: key,
        ..Default::default()
    }
}

/// A deb copy (`/usr/lib/raf/raf`, dpkg's list) on a fake root, the test's dispatcher made main.
fn world(name: &str) -> World {
    let dispatcher = Dispatcher::new();
    dispatcher.make_main();
    let fake = Fake::new(Os::Linux, name).program("/usr/lib/raf/raf");
    fake.write("/var/lib/dpkg/info/raf.list", "/usr/lib/raf/raf\n");
    let dir = std::env::temp_dir().join(format!("kompoz-updater-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("settings.preferences_pb");
    let store = Store::of(kompoz_datastore::PreferenceDataStoreFactory::create(None, Vec::new(), move || file.clone()));
    let server: Shared = Arc::default();
    World {
        dispatcher,
        engine: engine(&server),
        server,
        dir,
        store,
        installed: Rc::default(),
        exits: Rc::default(),
        opened: Rc::default(),
        _fake: Arc::new(fake),
    }
}

impl World {
    fn manager(&self, config: AppUpdateConfig, installs: bool) -> AppUpdateManager {
        let files = self.installed.clone();
        let installer_for: Rc<dyn Fn(&Detected) -> Option<Rc<dyn Installer>>> = if installs {
            Rc::new(move |_| {
                let installer: Rc<dyn Installer> = Rc::new(FakeInstaller {
                    files: files.clone(),
                    result: Rc::new(|_| {
                        // (the restart: this test program again, running only `the_restarted_program`, which tells
                        // the id it is given — the same on every system, no shell)
                        Ok(Installed::Restart(Restart::Program {
                            program: std::env::current_exe().unwrap(),
                            args: vec!["--ignored".into(), "--exact".into(), "tests::the_restarted_program".into()],
                        }))
                    }),
                });
                Some(installer)
            })
        } else {
            Rc::new(|_| None)
        };
        let (exits, opened) = (self.exits.clone(), self.opened.clone());
        AppUpdateManager::with_parts(
            config,
            Parts {
                environment: self._fake.clone(),
                engine: Some(Arc::new(self.engine.clone())),
                store: self.store.clone(),
                updates_dir: Some(self.dir.join("updates")),
                installer_for,
                exit: Rc::new(move || *exits.borrow_mut() += 1),
                open: Some(Rc::new(move |page| opened.borrow_mut().push(page))),
                args: vec!["--open".into()],
                arch: "x86_64".into(),
                schedule: false,
            },
        )
    }

    /// Runs the dispatcher until `done` (30 s at most).
    fn until(&self, what: &str, done: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            self.dispatcher.run_ready();
            if done() {
                return;
            }
            assert!(Instant::now() < deadline, "never: {what}");
            if !self.dispatcher.has_ready() {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }

    /// Runs until the manager's state is one `done` takes; it.
    fn state(&self, manager: &AppUpdateManager, what: &str, done: impl Fn(&AppUpdateState) -> bool) -> AppUpdateState {
        self.until(what, || done(&manager.state().value()));
        manager.state().value()
    }

    /// The release `tag` with `files` served, signed by `signer` where given.
    fn release(&self, tag: &str, files: &[(&str, &[u8])], signer: Option<u8>, sums_of: &[(&str, &[u8])]) {
        let mut s = self.server.lock().unwrap();
        let mut listed: Vec<(String, u64)> = Vec::new();
        for (name, bytes) in files {
            s.files.insert(name.to_string(), bytes.to_vec());
            listed.push((name.to_string(), bytes.len() as u64));
        }
        if !sums_of.is_empty() {
            let sums: String =
                sums_of.iter().map(|(name, bytes)| format!("{}  {name}\n", crate::sums::hex(&sha256(bytes)))).collect();
            if let Some(seed) = signer {
                let signature = sign(&key(seed), sums.as_bytes());
                listed.push(("SHA256SUMS.sig".into(), signature.len() as u64));
                s.files.insert("SHA256SUMS.sig".into(), signature);
            }
            listed.push(("SHA256SUMS".into(), sums.len() as u64));
            s.files.insert("SHA256SUMS".into(), sums.into_bytes());
        }
        let listed: Vec<(&str, u64)> = listed.iter().map(|(n, l)| (n.as_str(), *l)).collect();
        s.api.insert(LATEST.into(), (200, release_json(tag, false, false, &listed), Vec::new()));
    }

    fn requests(&self) -> Vec<String> {
        self.engine.request_history().iter().map(|r| r.url.to_string()).collect()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A file's answer held until the test lets it go (`release.send(())`), then `body` whole: the manager stays in the
/// state it is in meanwhile, however fast or slow the machine is.
fn gated(body: Vec<u8>) -> (std::sync::mpsc::Sender<()>, Arc<dyn Fn() -> ByteReadChannel + Send + Sync>) {
    let (release, gate) = std::sync::mpsc::channel::<()>();
    let gate = Arc::new(Mutex::new(gate));
    let answer = Arc::new(move || {
        let (writer, channel) = ByteReadChannel::pipe();
        let (body, gate) = (body.clone(), gate.clone());
        std::thread::spawn(move || {
            // (the test gone: the answer breaks off)
            if gate.lock().unwrap().recv().is_ok() && writer.write_blocking(&body) {
                writer.close();
            }
        });
        channel
    });
    (release, answer)
}

fn public(seed: u8) -> Option<String> {
    Some(key(seed).public_key().to_base64())
}

const PACKAGE: &[u8] = b"the new deb's bytes";

/// (What the next test restarts as its new version: told the old one's id, it writes it into that test's updates
/// folder, `world("full")`'s of that process.)
#[test]
#[ignore = "the restarted program of a_newer_release_is_checked_downloaded_verified_installed_and_restarted_by_the_app"]
fn the_restarted_program() {
    let Ok(wait) = std::env::var(crate::restart::WAIT_VARIABLE) else { return };
    let updates = std::env::temp_dir().join(format!("kompoz-updater-full-{wait}")).join("updates");
    std::fs::write(updates.join("restarted"), wait).unwrap();
}

#[test]
fn a_newer_release_is_checked_downloaded_verified_installed_and_restarted_by_the_app() {
    let w = world("full");
    w.release("v0.2.0", &[(DEB, PACKAGE), ("raf-0.2.0-linux-x86_64.rpm", b"rpm")], Some(7), &[(DEB, PACKAGE)]);
    let m = w.manager(config("0.1.0", public(7)), true);
    assert_eq!(m.install_kind(), InstallKind::Deb);
    assert!(m.can_install() && m.is_supported());
    m.check_for_update();
    assert_eq!(m.state().value(), AppUpdateState::Checking, "a check shown");
    let AppUpdateState::Available(info) = w.state(&m, "Available", |s| matches!(s, AppUpdateState::Available(_)))
    else {
        unreachable!()
    };
    assert_eq!((info.available_version.as_str(), info.tag.as_str()), ("0.2.0", "v0.2.0"));
    assert_eq!(info.update_availability, UpdateAvailability::UpdateAvailable);
    assert_eq!(info.install_assets.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), [DEB]);
    assert_eq!(info.total_bytes_to_download, PACKAGE.len() as u64);
    assert_eq!(info.release_page, "https://github.com/kasimtmc/Raf/releases/tag/v0.2.0");
    // The request as GitHub asks for it.
    let first = &w.engine.request_history()[0];
    assert_eq!(first.headers.get("Accept"), Some("application/vnd.github+json"));
    assert_eq!(first.headers.get("X-GitHub-Api-Version"), Some("2022-11-28"));
    assert_eq!(first.headers.get("User-Agent"), Some("Raf/0.1.0"));

    // Download and verify.
    m.start_update();
    w.state(&m, "Downloaded", |s| matches!(s, AppUpdateState::Downloaded(_)));
    let file = w.dir.join("updates").join(DEB);
    assert_eq!(std::fs::read(&file).unwrap(), PACKAGE);
    assert!(!w.dir.join("updates").join(format!("{DEB}.part")).exists());
    assert!(w.requests().iter().any(|u| u.ends_with("/SHA256SUMS.sig")));

    // The install: RestartRequired, and nothing started, nothing quit.
    m.complete_update();
    let state = w.state(&m, "RestartRequired", |s| matches!(s, AppUpdateState::RestartRequired { .. }));
    assert_eq!(state, AppUpdateState::RestartRequired { version: "0.2.0".into() });
    assert_eq!(*w.installed.borrow(), [Some(file)]);
    assert_eq!(*w.exits.borrow(), 0, "no restart by itself");
    assert!(!w.dir.join("updates/restarted").exists());
    // A check now is ignored (an update waits for its restart).
    m.check_for_update();
    assert!(matches!(m.state().value(), AppUpdateState::RestartRequired { .. }));

    // The app's restart: the new program told this one's id, this one quits.
    m.restart();
    assert_eq!(m.state().value(), AppUpdateState::Restarting);
    assert_eq!(*w.exits.borrow(), 1);
    let told = w.dir.join("updates/restarted");
    w.until("the new program started", || std::fs::read_to_string(&told).is_ok_and(|t| !t.is_empty()));
    assert_eq!(std::fs::read_to_string(&told).unwrap(), std::process::id().to_string());

    // The next start, of the new version: Installed once, then the mark cleared.
    let next = w.manager(config("0.2.0", public(7)), true);
    w.state(&next, "Installed", |s| matches!(s, AppUpdateState::Installed { .. }));
    w.until("started", || next.loaded());
    assert!(run(&w, load(&w.store)).installing.is_none(), "cleared");
    let again = w.manager(config("0.2.0", public(7)), true);
    w.until("started", || again.loaded());
    assert_eq!(again.state().value(), AppUpdateState::Idle, "once");
}

#[test]
fn up_to_date_and_the_etag_across_launches() {
    let w = world("etag");
    w.release("v0.1.0", &[(DEB, PACKAGE)], None, &[(DEB, PACKAGE)]);
    w.server.lock().unwrap().etag = Some("\"r1\"".into());
    let m = w.manager(config("0.1.0", None), true);
    m.check_for_update();
    let state = w.state(&m, "UpToDate", |s| matches!(s, AppUpdateState::UpToDate { .. }));
    assert!(matches!(state, AppUpdateState::UpToDate { .. }));
    // Asked again with the ETag: a 304, still up to date.
    m.check_for_update();
    w.until("the second check", || {
        w.engine.request_history().len() == 2 && !matches!(m.state().value(), AppUpdateState::Checking)
    });
    assert_eq!(w.engine.request_history()[1].headers.get("If-None-Match"), Some("\"r1\""));
    assert!(matches!(w.engine.response_history()[1].status.value, 304));
    assert!(matches!(m.state().value(), AppUpdateState::UpToDate { .. }));
    // A newer release under another ETag.
    w.release("v0.2.0", &[(DEB, PACKAGE)], None, &[(DEB, PACKAGE)]);
    w.server.lock().unwrap().etag = Some("\"r2\"".into());
    let info = ask(&w, &m).unwrap();
    assert_eq!(info.available_version, "0.2.0");
    assert!(matches!(m.state().value(), AppUpdateState::Available(_)), "a silent check's result shown");
    // The next launch: the ETag and the answer kept, a 304 gives the same release.
    let next = w.manager(config("0.1.0", None), true);
    let info = ask(&w, &next).unwrap();
    assert_eq!(info.available_version, "0.2.0");
    let last = w.engine.request_history().last().unwrap().clone();
    assert_eq!(last.headers.get("If-None-Match"), Some("\"r2\""));
    assert_eq!(w.engine.response_history().last().unwrap().status.value, 304);
}

/// `future` run as a coroutine of the world's dispatcher: its value.
fn run<T: 'static>(w: &World, future: impl Future<Output = T> + 'static) -> T {
    let out: Rc<RefCell<Option<T>>> = Rc::default();
    let slot = out.clone();
    CoroutineScope::new(&w.dispatcher).launch(async move {
        *slot.borrow_mut() = Some(future.await);
    });
    w.until("the coroutine", || out.borrow().is_some());
    out.borrow_mut().take().unwrap()
}

#[test]
fn the_checks_failures() {
    let w = world("failures");
    let m = w.manager(config("0.1.0", None), true);
    let answer = |status: u16, headers: &[(&str, &str)]| {
        let headers = headers.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect();
        w.server.lock().unwrap().api.insert(LATEST.into(), (status, "{}".into(), headers));
        m.check_for_update();
        let state = w.state(&m, "Failed", |s| matches!(s, AppUpdateState::Failed { .. }));
        let AppUpdateState::Failed { error, .. } = state else { unreachable!() };
        error
    };
    assert_eq!(answer(404, &[]), UpdateError::NoRelease);
    assert_eq!(
        answer(403, &[("x-ratelimit-remaining", "0"), ("x-ratelimit-reset", "1798000000")]),
        UpdateError::RateLimited { reset_at: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_000_000)) }
    );
    assert!(matches!(answer(429, &[]), UpdateError::RateLimited { .. }));
    assert!(matches!(
        answer(403, &[("x-ratelimit-remaining", "12")]),
        UpdateError::Http(kompoz_http::HttpException::ClientRequest(_))
    ));
    assert!(matches!(answer(500, &[]), UpdateError::Http(kompoz_http::HttpException::ServerResponse(_))));
    assert!(matches!(answer(200, &[]), UpdateError::BadRelease(_)), "{{}} isn't a release");
    // A silent check's failure leaves the state; the error is its caller's.
    w.release("v0.1.0", &[], None, &[]);
    m.check_for_update();
    w.state(&m, "UpToDate", |s| matches!(s, AppUpdateState::UpToDate { .. }));
    w.server.lock().unwrap().api.insert(LATEST.into(), (502, String::new(), Vec::new()));
    let error = ask(&w, &m).unwrap_err();
    assert!(matches!(error, UpdateError::Http(_)));
    assert!(matches!(m.state().value(), AppUpdateState::UpToDate { .. }));
    // A repository that isn't owner/repo, a version that isn't SemVer.
    let bad = w.manager(AppUpdateConfig { repository: "raf".into(), ..config("0.1.0", None) }, true);
    assert!(matches!(ask(&w, &bad), Err(UpdateError::BadRelease(_))));
    let bad = w.manager(config("1.0", None), true);
    w.release("v0.2.0", &[], None, &[]);
    assert!(matches!(ask(&w, &bad), Err(UpdateError::BadRelease(e)) if e.contains("SemVer")));
}

/// The update of a world whose release is set: start_update until it fails; its error.
fn update_error(w: &World, key: Option<String>) -> UpdateError {
    let m = w.manager(config("0.1.0", key), true);
    m.check_for_update();
    w.state(&m, "Available", |s| matches!(s, AppUpdateState::Available(_)));
    m.start_update();
    let state = w.state(&m, "Failed", |s| matches!(s, AppUpdateState::Failed { .. } | AppUpdateState::Downloaded(_)));
    match state {
        AppUpdateState::Failed { error, info } => {
            assert!(info.is_some(), "the release kept: Update again, or its page");
            error
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn sha256sums_and_its_signature() {
    let w = world("sums");
    // No SHA256SUMS; no line for the file.
    w.release("v0.2.0", &[(DEB, PACKAGE)], None, &[]);
    assert_eq!(update_error(&w, None), UpdateError::NoChecksum);
    w.release("v0.2.0", &[(DEB, PACKAGE)], None, &[("other.deb", b"x")]);
    assert_eq!(update_error(&w, None), UpdateError::NoChecksum);
    // A key: the signature required, of that key, of these bytes.
    w.release("v0.2.0", &[(DEB, PACKAGE)], None, &[(DEB, PACKAGE)]);
    assert_eq!(update_error(&w, public(7)), UpdateError::NoSignature);
    w.release("v0.2.0", &[(DEB, PACKAGE)], Some(9), &[(DEB, PACKAGE)]);
    assert_eq!(update_error(&w, public(7)), UpdateError::BadSignature, "another key's");
    {
        let mut s = w.server.lock().unwrap();
        let sums = s.files.get_mut("SHA256SUMS").unwrap();
        sums[0] ^= 1;
    }
    w.release_sig_keep(9);
    assert_eq!(update_error(&w, public(9)), UpdateError::BadSignature, "SHA256SUMS changed after signing");
    // The file isn't SHA256SUMS's: its digest, its length.
    w.release("v0.2.0", &[(DEB, b"tampered bytes!!!!!")], Some(7), &[(DEB, PACKAGE)]);
    assert_eq!(update_error(&w, public(7)), UpdateError::ChecksumMismatch { file: DEB.into() });
    // (the release says the right size; the body is shorter, longer)
    w.release("v0.2.0", &[(DEB, PACKAGE)], None, &[(DEB, PACKAGE)]);
    w.server.lock().unwrap().files.insert(DEB.into(), PACKAGE[..5].to_vec());
    assert!(
        matches!(update_error(&w, None), UpdateError::Http(kompoz_http::HttpException::Io(e)) if e.contains("ended after 5"))
    );
    w.server.lock().unwrap().files.insert(DEB.into(), [PACKAGE, b"more"].concat());
    assert_eq!(update_error(&w, None), UpdateError::ChecksumMismatch { file: DEB.into() });
    assert!(!w.dir.join("updates").join(format!("{DEB}.part")).exists(), "no .part left");
    // Signed and no key: SHA256SUMS alone, the signature not even fetched.
    w.release("v0.2.0", &[(DEB, PACKAGE)], Some(7), &[(DEB, PACKAGE)]);
    let before = w.engine.request_history().len();
    let m = w.manager(config("0.1.0", None), true);
    m.check_for_update();
    w.state(&m, "Available", |s| matches!(s, AppUpdateState::Available(_)));
    m.start_update();
    w.state(&m, "Downloaded", |s| matches!(s, AppUpdateState::Downloaded(_)));
    assert!(!w.requests()[before..].iter().any(|u| u.ends_with(".sig")));
    // No file for this copy; two alike.
    w.release("v0.2.0", &[("raf-0.2.0-linux-x86_64.rpm", b"r")], None, &[("raf-0.2.0-linux-x86_64.rpm", b"r")]);
    assert_eq!(update_error(&w, None), UpdateError::NoAsset);
    let two = [("raf-a-0.2.0-linux-x86_64.deb", b"a" as &[u8]), ("raf-b-0.2.0-linux-x86_64.deb", b"b")];
    w.release("v0.2.0", &two, None, &two);
    assert!(matches!(update_error(&w, None), UpdateError::BadRelease(e) if e.contains("2 files end in")));
}

impl World {
    /// The signature of key `seed` over SHA256SUMS as it is now kept, but SHA256SUMS then changed back (a signature
    /// of other bytes).
    fn release_sig_keep(&self, seed: u8) {
        let mut s = self.server.lock().unwrap();
        let changed = s.files["SHA256SUMS"].clone();
        let signature = sign(&key(seed), &changed);
        let mut original = changed;
        original[0] ^= 1;
        s.files.insert("SHA256SUMS".into(), original);
        s.files.insert("SHA256SUMS.sig".into(), signature);
    }
}

#[test]
fn the_downloads_progress_and_its_cancel() {
    let w = world("cancel");
    let big: Vec<u8> = (0..(3u32 << 20)).map(|i| (i % 251) as u8).collect();
    w.release("v0.2.0", &[(DEB, &big)], None, &[(DEB, &big)]);
    let gone = Arc::new(Mutex::new(false));
    let (body, flag) = (big.clone(), gone.clone());
    w.server.lock().unwrap().streamed.insert(
        DEB.into(),
        Arc::new(move || {
            let (writer, channel) = ByteReadChannel::pipe();
            let (body, flag) = (body.clone(), flag.clone());
            std::thread::spawn(move || {
                // Half of it, then a wait while the reader is there (a stalled server).
                for part in body[..body.len() / 2].chunks(64 << 10) {
                    if !writer.write_blocking(part) {
                        break;
                    }
                }
                while !writer.is_reader_gone() {
                    std::thread::sleep(Duration::from_millis(5));
                }
                *flag.lock().unwrap() = true;
            });
            channel
        }),
    );
    let m = w.manager(config("0.1.0", None), true);
    m.check_for_update();
    w.state(&m, "Available", |s| matches!(s, AppUpdateState::Available(_)));
    m.start_update();
    let state = w.state(
        &m,
        "a mebibyte",
        |s| matches!(s, AppUpdateState::Downloading { bytes_downloaded, .. } if *bytes_downloaded >= 1 << 20),
    );
    let AppUpdateState::Downloading { total_bytes_to_download, .. } = state else { unreachable!() };
    assert_eq!(total_bytes_to_download, big.len() as u64);
    // A check meanwhile is ignored.
    m.check_for_update();
    assert!(matches!(m.state().value(), AppUpdateState::Downloading { .. }));
    m.cancel();
    assert!(matches!(m.state().value(), AppUpdateState::Available(_)));
    w.until("the exchange stopped", || *gone.lock().unwrap());
    w.until("the .part removed", || !w.dir.join("updates").join(format!("{DEB}.part")).exists());
    // The whole of it then (the plain file served): Downloading, Verifying, Downloaded, and nothing else between.
    // (Each state the manager set, from its history: a collector of the state flow may miss one, the flow being
    // conflated, as a fast download goes from Verifying to Downloaded before the collector runs.)
    w.server.lock().unwrap().streamed.clear();
    let before = m.history().len();
    m.start_update();
    w.state(&m, "Downloaded", |s| matches!(s, AppUpdateState::Downloaded(_)));
    let mut seen: Vec<String> = Vec::new();
    for s in &m.history()[before..] {
        let name = match s {
            AppUpdateState::Downloading { .. } => "downloading".to_string(),
            AppUpdateState::Verifying(_) => "verifying".to_string(),
            AppUpdateState::Downloaded(_) => "downloaded".to_string(),
            other => format!("{other:?}"),
        };
        if seen.last() != Some(&name) {
            seen.push(name);
        }
    }
    assert_eq!(seen, ["downloading", "verifying", "downloaded"]);
    assert_eq!(std::fs::read(w.dir.join("updates").join(DEB)).unwrap(), big);
}

#[test]
fn a_copy_that_doesnt_install_itself_offers_the_release_page() {
    let w = world("page");
    w.release("v0.2.0", &[(DEB, PACKAGE)], None, &[(DEB, PACKAGE)]);
    let m = w.manager(config("0.1.0", None), false);
    assert!(!m.can_install());
    m.check_for_update();
    let AppUpdateState::Available(info) = w.state(&m, "Available", |s| matches!(s, AppUpdateState::Available(_)))
    else {
        unreachable!()
    };
    assert!(info.install_assets.is_empty() && info.total_bytes_to_download == 0);
    m.update();
    assert_eq!(*w.opened.borrow(), ["https://github.com/kasimtmc/Raf/releases/tag/v0.2.0"]);
    assert!(matches!(m.state().value(), AppUpdateState::Available(_)));
    // update() on one that does: downloaded, then installed (one button), RestartRequired.
    let m = w.manager(config("0.1.0", None), true);
    m.check_for_update();
    w.state(&m, "Available", |s| matches!(s, AppUpdateState::Available(_)));
    m.update();
    w.state(&m, "RestartRequired", |s| matches!(s, AppUpdateState::RestartRequired { .. }));
    assert_eq!(*w.exits.borrow(), 0);
}

#[test]
fn the_update_flow_tells_each_version_once() {
    let w = world("flow");
    w.release("v0.2.0", &[(DEB, PACKAGE)], None, &[(DEB, PACKAGE)]);
    // (the file's answer held: the manager stays Downloading until the flow told it)
    let (release, answer) = gated(PACKAGE.to_vec());
    w.server.lock().unwrap().streamed.insert(DEB.into(), answer);
    let m = w.manager(config("0.1.0", None), true);
    let results: Rc<RefCell<Vec<AppUpdateResult>>> = Rc::default();
    let into = results.clone();
    // (the flow asks for a check itself)
    CoroutineScope::new(&w.dispatcher).launch(m.request_update_flow().collect(move |r| into.borrow_mut().push(r)));
    w.until("Available told", || !results.borrow().is_empty());
    assert!(matches!(&results.borrow()[0], AppUpdateResult::Available(i) if i.available_version == "0.2.0"));
    // Another launch: the same version isn't told again.
    let next = w.manager(config("0.1.0", None), true);
    let told: Rc<RefCell<Vec<AppUpdateResult>>> = Rc::default();
    let into = told.clone();
    CoroutineScope::new(&w.dispatcher).launch(next.request_update_flow().collect(move |r| into.borrow_mut().push(r)));
    w.state(&next, "Available", |s| matches!(s, AppUpdateState::Available(_)));
    // (the flow given Available: what it was woken for run)
    w.until("the flow ran", || !w.dispatcher.has_ready());
    next.start_update();
    let downloading =
        |r: &AppUpdateResult| matches!(r, AppUpdateResult::InProgress(AppUpdateState::Downloading { .. }));
    w.until("Downloading told", || told.borrow().iter().any(downloading));
    release.send(()).unwrap();
    w.until("Downloaded told", || told.borrow().iter().any(|r| matches!(r, AppUpdateResult::Downloaded(_))));
    let told = told.borrow();
    assert!(!told.iter().any(|r| matches!(r, AppUpdateResult::Available(_))), "{told:?}");
    assert!(downloading(&told[0]) && matches!(told.last(), Some(AppUpdateResult::Downloaded(_))), "{told:?}");
}

#[test]
fn pre_releases_from_the_list() {
    let w = world("pre");
    let list =
        format!("[{},{}]", release_json("v0.2.0", false, false, &[]), release_json("v0.3.0-beta.1", true, false, &[]),);
    w.server
        .lock()
        .unwrap()
        .api
        .insert("https://api.github.com/repos/kasimtmc/Raf/releases?per_page=20".into(), (200, list, Vec::new()));
    let m = w.manager(AppUpdateConfig { prereleases: true, ..config("0.2.0", None) }, true);
    let info = ask(&w, &m).unwrap();
    assert_eq!((info.available_version.as_str(), info.prerelease), ("0.3.0-beta.1", true));
    // A pre-release of the running version's next isn't older than it: 0.3.0-beta.1 < 0.3.0.
    let m = w.manager(AppUpdateConfig { prereleases: true, ..config("0.3.0", None) }, true);
    let info = ask(&w, &m).unwrap();
    assert_eq!(info.update_availability, UpdateAvailability::UpdateNotAvailable);
}

#[test]
fn auto_check_is_kept_and_the_first_checks_time() {
    let w = world("auto");
    let m = w.manager(config("0.1.0", None), true);
    w.until("read", || m.loaded());
    assert!(m.auto_check().value(), "on unless turned off");
    m.set_auto_check(false);
    assert!(!m.auto_check().value());
    let deadline = Instant::now() + Duration::from_secs(30);
    while run(&w, load(&w.store)).auto_check {
        assert!(Instant::now() < deadline, "never written");
    }
    let next = w.manager(config("0.1.0", None), true);
    w.until("read again", || next.loaded());
    assert!(!next.auto_check().value());

    let (first, interval) = (Duration::from_secs(20), Duration::from_secs(12 * 3600));
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    assert_eq!(first_delay(now, None, first, interval), first, "never checked");
    assert_eq!(first_delay(now, Some(now - Duration::from_secs(13 * 3600)), first, interval), first, "long ago");
    assert_eq!(
        first_delay(now, Some(now - Duration::from_secs(3600)), first, interval),
        Duration::from_secs(11 * 3600)
    );
    assert_eq!(
        first_delay(now, Some(now - Duration::from_secs(12 * 3600 - 5)), first, interval),
        first,
        "at least 20 s"
    );
    assert_eq!(first_delay(now, Some(now + Duration::from_secs(60)), first, interval), first, "a clock set back");
}

/// What `store` keeps now.
fn load(store: &Store) -> impl Future<Output = crate::store::Saved> + 'static {
    let store = store.clone();
    async move { store.load().await }
}

/// `manager`'s `request_app_update_info()`, run to its end.
fn ask(w: &World, manager: &AppUpdateManager) -> Result<AppUpdateInfo, UpdateError> {
    let manager = manager.clone();
    run(w, async move { manager.request_app_update_info().await })
}
