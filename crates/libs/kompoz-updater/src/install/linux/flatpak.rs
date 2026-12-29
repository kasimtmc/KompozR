//! The Flatpak install (updater.md section 6.2), through the Flatpak portal (`org.freedesktop.portal.Flatpak`: every
//! sandbox has it, no permission to add) on the core's D-Bus client:
//!
//! - **From the install's remote**: `CreateUpdateMonitor()`, then `UpdateMonitor.Update()`, its `Progress` followed
//!   to its end. Done: the state `RestartRequired`; `restart()` calls `Spawn(…, LATEST_VERSION)` and this one quits.
//! - **A bundle's install** (`flatpak install <file>.flatpak`, as the packager's Flatpak is installed: its origin
//!   has no URL, so Flatpak's update of it is empty): the release's `.flatpak`, downloaded and verified as every
//!   kind's file, opened with the software center (`xdg-open` in the sandbox: flatpak-xdg-utils hands it to the
//!   OpenURI portal's `OpenFile`), which installs it ([`Installed::HandedToSystem`]: the new version is its next start).
//!   So too where the portal's update is refused for the new version's permissions (`NotSupported`: "updates have
//!   to be done with the system tools"), fails, or there is no portal.
//!
//! A sandboxed app can't tell its install's origin (`/.flatpak-info` doesn't say it, the installation's files
//! aren't in the sandbox), so the portal is asked first and the bundle follows whatever it couldn't do; its
//! permission prompt ("Allow Raf to update itself?") denied is [`UpdateError::NotAuthorized`].
//!
//! **The restart's wait**: `Spawn` starts the new version in a new sandbox, whose process ids aren't this one's
//! (`KOMPOZ_UPDATE_WAIT`'s pid means nothing there). This process instead holds a lock (`flock`) on a file of the
//! updater's folder — the app's cache, the same path in every sandbox of the app — from just before `Spawn` until
//! it ends (the kernel lets go of it then, however it ends), and the new one is started with
//! `KOMPOZ_UPDATE_WAIT_LOCK=<that file>`: its library's register hook waits up to 10 s to take the lock
//! ([`finish_restart`]), before the app's single-instance claim.

use super::Tools;
use crate::install::{InstallEvents, InstallJob, Installed, Installer};
use crate::restart::{Restart, WAIT_LIMIT};
use crate::state::UpdateError;
use kompoz_http::LocalBoxFuture;
use kompoz_platform_sys::linux::dbus::{BUS_TIMEOUT, Connection, Error, MatchRule, Type, Value};
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const PORTAL: &str = "org.freedesktop.portal.Flatpak";
const PORTAL_PATH: &str = "/org/freedesktop/portal/Flatpak";
const MONITOR: &str = "org.freedesktop.portal.Flatpak.UpdateMonitor";
/// `Spawn`'s flag: the latest installed version of the app, not the running one's.
const SPAWN_LATEST_VERSION: u32 = 2;
/// The variable the new version is started with: the lock file the old one holds until it ends.
pub(crate) const WAIT_LOCK_VARIABLE: &str = "KOMPOZ_UPDATE_WAIT_LOCK";
/// The lock file's name in the updater's folder.
const LOCK_FILE: &str = "flatpak-restart.lock";
/// How long `Update()`'s answer may take: the portal asks the user's permission before it answers.
const UPDATE_CALL_TIMEOUT: Duration = Duration::from_secs(600);
/// How long the update may go without a word of progress (it downloads from the remote) before it is given up.
const PROGRESS_IDLE: Duration = Duration::from_secs(600);

/// The lock this process holds for the version it started (released as the process ends).
static HELD: Mutex<Option<File>> = Mutex::new(None);

pub(crate) struct FlatpakInstaller {
    /// The session bus's address (none: the session's own; a test's bus).
    pub(crate) address: Option<String>,
    pub(crate) tools: Tools,
    pub(crate) idle: Duration,
}

impl FlatpakInstaller {
    pub(crate) fn system() -> FlatpakInstaller {
        FlatpakInstaller { address: None, tools: Tools::system(), idle: PROGRESS_IDLE }
    }
}

/// How the portal's update ended.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Outcome {
    /// The new version is installed from the remote.
    Done,
    /// Nothing to install from the remote (a bundle's install, or the remote hasn't the release yet).
    Empty,
    /// The user didn't allow the app to update itself.
    Denied,
    /// Not done (the new version's new permissions, the remote's failure, no portal): why.
    NotDone(String),
}

impl Installer for FlatpakInstaller {
    fn install(
        &self,
        job: InstallJob,
        events: InstallEvents,
    ) -> LocalBoxFuture<'static, Result<Installed, UpdateError>> {
        let _ = events;
        let address = self.address.clone();
        let tools = self.tools.clone();
        let idle = self.idle;
        Box::pin(async move {
            let portal = address.clone();
            let outcome = kompoz_coroutines::with_background(move || update(portal.as_deref(), idle)).await;
            match outcome {
                Outcome::Done => {
                    let program = job.detected.program.clone().ok_or(UpdateError::NoAsset)?;
                    let lock = job.staging.join(LOCK_FILE);
                    let args = job.args;
                    Ok(Installed::Restart(Restart::Own(Box::new(move || {
                        spawn_latest(address.as_deref(), &program, &args, &lock)
                    }))))
                }
                Outcome::Denied => Err(UpdateError::NotAuthorized),
                Outcome::Empty | Outcome::NotDone(_) => {
                    let why = match &outcome {
                        Outcome::NotDone(why) => why.clone(),
                        _ => "the install's remote has no newer version".into(),
                    };
                    let file = job.file.clone().ok_or(UpdateError::InstallFailed { code: None, message: why })?;
                    kompoz_coroutines::with_background(move || open_bundle(&tools, &file)).await?;
                    Ok(Installed::HandedToSystem)
                }
            }
        })
    }
}

fn connect(address: Option<&str>) -> Result<Connection, Error> {
    match address {
        Some(a) => Connection::open(a),
        None => Connection::session(),
    }
}

fn options(entries: Vec<(&str, Value)>) -> Value {
    let entries = entries.into_iter().map(|(k, v)| (Value::str(k), Value::variant(v))).collect();
    Value::dict(Type::String, Type::Variant, entries)
}

/// The app updated from its install's remote by the Flatpak portal (on the bus at `address`, none: the session's):
/// an update monitor made, `Update()` asked, its progress followed to its end (`idle`: the longest silence).
pub(crate) fn update(address: Option<&str>, idle: Duration) -> Outcome {
    let mut bus = match connect(address) {
        Ok(bus) => bus,
        Err(e) => return Outcome::NotDone(e.to_string()),
    };
    let token = format!("kompoz_updater_{}", std::process::id());
    let created = bus.call_method(
        PORTAL,
        PORTAL_PATH,
        PORTAL,
        "CreateUpdateMonitor",
        vec![options(vec![("handle_token", Value::str(token))])],
        BUS_TIMEOUT,
    );
    let handle = match created.as_deref() {
        Ok([Value::ObjectPath(handle), ..]) => handle.clone(),
        Ok(_) => return Outcome::NotDone("the Flatpak portal gave no update monitor".into()),
        Err(e) => return Outcome::NotDone(format!("the Flatpak portal: {e}")),
    };
    let outcome = follow(&mut bus, &handle, idle);
    let _ = bus.call_method(PORTAL, &handle, MONITOR, "Close", Vec::new(), BUS_TIMEOUT);
    outcome
}

fn follow(bus: &mut Connection, handle: &str, idle: Duration) -> Outcome {
    let progress = MatchRule::signal().interface(MONITOR).member("Progress").path(handle);
    if let Err(e) = bus.add_match(&progress) {
        return Outcome::NotDone(e.to_string());
    }
    let asked = bus.call_method(
        PORTAL,
        handle,
        MONITOR,
        "Update",
        vec![Value::str(""), options(Vec::new())],
        UPDATE_CALL_TIMEOUT,
    );
    if let Err(e) = asked {
        return refused(e.remote_name().unwrap_or_default(), &e.to_string());
    }
    loop {
        let message = match bus.read(Some(idle), None) {
            Ok(Some(m)) => m,
            Ok(None) => return Outcome::NotDone(format!("the Flatpak portal's update said nothing for {idle:?}")),
            Err(e) => return Outcome::NotDone(e.to_string()),
        };
        if !message.is_signal(MONITOR, "Progress") || message.path.as_deref() != Some(handle) {
            continue;
        }
        let Some(info) = message.arg(0) else { continue };
        let field = |key: &str| info.get(key).map(Value::unwrap_variants);
        match field("status").and_then(Value::as_u32) {
            Some(0) | None => {}
            Some(1) => return Outcome::Empty,
            Some(2) => return Outcome::Done,
            Some(_) => {
                let name = field("error").and_then(Value::as_str).unwrap_or_default().to_string();
                let text = field("error_message").and_then(Value::as_str).unwrap_or_default().to_string();
                return refused(&name, &format!("{name}: {text}"));
            }
        }
    }
}

/// What an error of the portal's update means.
fn refused(name: &str, message: &str) -> Outcome {
    match name {
        "org.freedesktop.DBus.Error.AccessDenied" => Outcome::Denied,
        _ => Outcome::NotDone(message.to_string()),
    }
}

/// The verified bundle at `file` opened with the software center: `xdg-open` (in the sandbox, flatpak-xdg-utils'
/// own, which hands the file to the OpenURI portal).
pub(crate) fn open_bundle(tools: &Tools, file: &Path) -> Result<(), UpdateError> {
    let opener = tools.find("xdg-open").ok_or_else(|| UpdateError::InstallFailed {
        code: None,
        message: "no xdg-open to open the bundle with the software center".into(),
    })?;
    match super::run(&opener, &[super::arg(file)])? {
        (Some(0), _) => Ok(()),
        (code, message) => Err(UpdateError::InstallFailed { code, message }),
    }
}

/// `restart()`'s part: the lock taken (held until this process ends), then the latest version of the app started
/// by the portal's `Spawn` with this one's arguments and the lock's path to wait on.
pub(crate) fn spawn_latest(
    address: Option<&str>,
    program: &Path,
    args: &[std::ffi::OsString],
    lock: &Path,
) -> Result<(), String> {
    use std::os::unix::ffi::OsStrExt;
    let held = hold(lock).map_err(|e| format!("{}: {e}", lock.display()))?;
    let bytes = |b: &[u8]| {
        let mut b = b.to_vec();
        b.push(0);
        Value::array(Type::Byte, b.into_iter().map(Value::Byte).collect())
    };
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
    let argv: Vec<Value> = std::iter::once(program.as_os_str())
        .chain(args.iter().map(|a| a.as_os_str()))
        .map(|a| bytes(a.as_bytes()))
        .collect();
    let envs = Value::dict(
        Type::String,
        Type::String,
        vec![(Value::str(WAIT_LOCK_VARIABLE), Value::str(lock.to_string_lossy()))],
    );
    let body = vec![
        bytes(cwd.as_os_str().as_bytes()),
        Value::array(Type::Array(Box::new(Type::Byte)), argv),
        Value::dict(Type::Uint32, Type::UnixFd, Vec::new()),
        envs,
        Value::Uint32(SPAWN_LATEST_VERSION),
        options(Vec::new()),
    ];
    let spawned =
        connect(address).and_then(|mut bus| bus.call_method(PORTAL, PORTAL_PATH, PORTAL, "Spawn", body, BUS_TIMEOUT));
    match spawned {
        Ok(_) => {
            *HELD.lock().unwrap_or_else(|e| e.into_inner()) = Some(held);
            Ok(())
        }
        Err(e) => Err(format!("the Flatpak portal's Spawn: {e}")),
    }
}

/// The lock file at `path` made and locked by this process (never waited for: no other holds it).
fn hold(path: &Path) -> std::io::Result<File> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file = File::create(path)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(std::io::Error::other("held by another process")),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// The library's register hook's part for a Flatpak's restart: started with `KOMPOZ_UPDATE_WAIT_LOCK`, wait (at
/// most 10 s) for the old version to end, whose lock lets go as it does; the file removed after.
pub(crate) fn finish_restart() {
    let Some(path) = kompoz_runtime::environment::var(WAIT_LOCK_VARIABLE).filter(|p| !p.is_empty()) else { return };
    let path = PathBuf::from(path);
    if !wait_for_lock(&path, WAIT_LIMIT) {
        kompoz_platform_sys::system::log(&format!(
            "kompoz-updater: the old version still runs after {} s: this one starts anyway",
            WAIT_LIMIT.as_secs()
        ));
    }
    let _ = std::fs::remove_file(&path);
}

/// Waits up to `limit` until the lock on `path` can be taken (its holder ended); whether it could (no file: at once).
pub(crate) fn wait_for_lock(path: &Path, limit: Duration) -> bool {
    let Ok(file) = File::open(path) else { return true };
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => {
                let _ = file.unlock();
                return true;
            }
            Err(TryLockError::WouldBlock) if start.elapsed() < limit => std::thread::sleep(Duration::from_millis(20)),
            Err(TryLockError::WouldBlock) => return false,
            Err(TryLockError::Error(_)) => return true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Dir, block_on, events, job};
    use super::*;
    use crate::kind::{Detected, InstallKind};
    use kompoz_platform_sys::linux::dbus::testing::{TIMEOUT, TestBus};
    use kompoz_platform_sys::linux::dbus::{Message, MessageType, errors};
    use std::sync::mpsc;

    /// `RequestName`'s answer: the name is this connection's now (`DBUS_REQUEST_NAME_REPLY_PRIMARY_OWNER`).
    const PRIMARY_OWNER: u32 = 1;

    /// What the fake portal answers `Update()` with: an error, or the progress signals' statuses (with an error
    /// name for a failure).
    #[derive(Clone)]
    enum Plays {
        Refuses(&'static str),
        Progress(Vec<u32>, &'static str),
    }

    /// The Flatpak portal played on `bus`: what it was asked, sent on the channel (`Spawn`'s body too).
    fn portal(bus: &TestBus, plays: Plays) -> (mpsc::Receiver<(String, Vec<Value>)>, std::thread::JoinHandle<()>) {
        let mut portal = bus.connect();
        // The name the portal's once the bus says so: a portal of the test's earlier part may hold it still (its
        // connection closed, the bus not yet done with it), this one queued then until the bus drops that one.
        // Asked meanwhile, the bus would hand the call to the old one, gone without replying.
        if portal.request_name(PORTAL, 0).unwrap() != PRIMARY_OWNER {
            loop {
                let m = portal.read(Some(TIMEOUT), None).unwrap().expect("the portal's name never came");
                if m.kind == MessageType::Signal
                    && m.member.as_deref() == Some("NameAcquired")
                    && m.arg(0).and_then(Value::as_str) == Some(PORTAL)
                {
                    break;
                }
            }
        }
        let (heard, hear) = mpsc::channel();
        let side = std::thread::spawn(move || {
            while let Ok(Some(m)) = portal.read(Some(TIMEOUT), None) {
                if m.kind != MessageType::MethodCall {
                    continue;
                }
                let member = m.member.clone().unwrap_or_default();
                let _ = heard.send((member.clone(), m.body.clone()));
                match member.as_str() {
                    "CreateUpdateMonitor" => {
                        let token = m.arg(0).and_then(|o| o.get("handle_token")).map(Value::unwrap_variants);
                        let token = token.and_then(Value::as_str).unwrap_or("t").to_string();
                        let sender = m.sender.clone().unwrap_or_default().trim_start_matches(':').replace('.', "_");
                        let handle = format!("/org/freedesktop/portal/Flatpak/update_monitor/{sender}/{token}");
                        portal.reply(&m, vec![Value::path(handle)]).unwrap();
                    }
                    "Update" => match &plays {
                        Plays::Refuses(name) => portal.reply_error(&m, name, "no").unwrap(),
                        Plays::Progress(statuses, error) => {
                            portal.reply(&m, Vec::new()).unwrap();
                            let path = m.path.clone().unwrap();
                            for status in statuses {
                                let mut info =
                                    vec![("status", Value::Uint32(*status)), ("progress", Value::Uint32(50))];
                                if *status == 3 {
                                    info.push(("error", Value::str(*error)));
                                    info.push(("error_message", Value::str("it failed")));
                                }
                                let signal = Message::signal(&path, MONITOR, "Progress").with_body(vec![options(info)]);
                                portal.send(&signal).unwrap();
                            }
                        }
                    },
                    "Close" => {
                        portal.reply(&m, Vec::new()).unwrap();
                        return;
                    }
                    "Spawn" => {
                        portal.reply(&m, vec![Value::Uint32(4242)]).unwrap();
                        return;
                    }
                    _ => portal.reply_error(&m, errors::UNKNOWN_METHOD, "unknown").unwrap(),
                }
            }
        });
        (hear, side)
    }

    fn flatpak_job(dir: &Dir, file: Option<PathBuf>) -> InstallJob {
        let mut detected = Detected::of(InstallKind::Flatpak);
        detected.program = Some("/app/lib/raf/raf".into());
        job(detected, file, dir.path("updates"))
    }

    fn installer(bus: &TestBus, dir: &Dir) -> FlatpakInstaller {
        FlatpakInstaller { address: Some(bus.address.clone()), tools: dir.tools(), idle: TIMEOUT }
    }

    fn members(hear: &mpsc::Receiver<(String, Vec<Value>)>) -> Vec<String> {
        hear.try_iter().map(|(m, _)| m).collect()
    }

    #[test]
    fn the_portals_update_then_spawn_with_the_lock_to_wait_on() {
        let Some(bus) = TestBus::start() else { return };
        let dir = Dir::new("flatpak-portal");
        let (hear, side) = portal(&bus, Plays::Progress(vec![0, 0, 2], ""));
        let installed = block_on(installer(&bus, &dir).install(flatpak_job(&dir, None), events().0)).unwrap();
        side.join().unwrap();
        assert_eq!(members(&hear), ["CreateUpdateMonitor", "Update", "Close"]);
        // No restart by itself: restart() spawns the latest version.
        let Installed::Restart(Restart::Own(start)) = installed else { panic!("not the portal's restart") };
        let (hear, side) = portal(&bus, Plays::Refuses(errors::FAILED));
        start().unwrap();
        side.join().unwrap();
        let (member, body) = hear.recv_timeout(TIMEOUT).unwrap();
        assert_eq!(member, "Spawn");
        let text = |v: &Value| {
            let b: Vec<u8> = v.items().unwrap().iter().map(|b| b.as_u8().unwrap()).collect();
            String::from_utf8(b).unwrap()
        };
        let argv: Vec<String> = body[1].items().unwrap().iter().map(text).collect();
        assert_eq!(argv, ["/app/lib/raf/raf\0", "--open\0", "a b\0"]);
        let lock = dir.path("updates").join(LOCK_FILE);
        assert_eq!(body[3].get(WAIT_LOCK_VARIABLE).and_then(Value::as_str), Some(lock.to_str().unwrap()));
        assert_eq!(body[4], Value::Uint32(SPAWN_LATEST_VERSION));
        // The new one's wait: the lock held while this process runs; free once its holder is gone.
        let start = Instant::now();
        assert!(!wait_for_lock(&lock, Duration::from_millis(150)));
        assert!(start.elapsed() >= Duration::from_millis(150));
        HELD.lock().unwrap().take();
        assert!(wait_for_lock(&lock, Duration::from_secs(5)));
        assert!(wait_for_lock(&dir.path("nothing.lock"), Duration::from_secs(5)), "no file: at once");
    }

    #[test]
    fn a_bundles_install_opens_the_bundle_with_the_software_center() {
        let Some(bus) = TestBus::start() else { return };
        let dir = Dir::new("flatpak-bundle");
        dir.stub("xdg-open", "exit 0");
        let file = dir.write("updates/raf-0.2.0-linux-x86_64.flatpak", "bundle", 0o644);
        let bundle = file.to_string_lossy().into_owned();
        // An empty update (a bundle's origin has no URL), the new version's new permissions, a failure, no portal.
        for plays in [
            Some(Plays::Progress(vec![0, 1], "")),
            Some(Plays::Refuses("org.freedesktop.DBus.Error.NotSupported")),
            Some(Plays::Progress(vec![3], errors::FAILED)),
            None,
        ] {
            let _ = std::fs::remove_file(dir.path("xdg-open.argv"));
            let side = plays.map(|p| portal(&bus, p));
            let installed = block_on(installer(&bus, &dir).install(flatpak_job(&dir, Some(file.clone())), events().0));
            assert!(matches!(installed, Ok(Installed::HandedToSystem)), "{:?}", installed.err());
            assert_eq!(dir.argv("xdg-open").unwrap(), std::slice::from_ref(&bundle));
            if let Some((_, side)) = side {
                side.join().unwrap();
            }
        }
        // The opener failing, or none: the install failed (the card offers the release page).
        dir.stub("xdg-open", "echo 'no handler' >&2; exit 4");
        let (_, side) = portal(&bus, Plays::Progress(vec![1], ""));
        let failed = block_on(installer(&bus, &dir).install(flatpak_job(&dir, Some(file.clone())), events().0));
        side.join().unwrap();
        assert!(
            matches!(failed, Err(UpdateError::InstallFailed { code: Some(4), ref message }) if message == "no handler")
        );
    }

    #[test]
    fn the_users_refusal_is_not_authorized() {
        let Some(bus) = TestBus::start() else { return };
        let dir = Dir::new("flatpak-denied");
        let file = dir.write("updates/raf.flatpak", "bundle", 0o644);
        let (hear, side) = portal(&bus, Plays::Refuses("org.freedesktop.DBus.Error.AccessDenied"));
        let result = block_on(installer(&bus, &dir).install(flatpak_job(&dir, Some(file)), events().0));
        side.join().unwrap();
        assert!(matches!(result, Err(UpdateError::NotAuthorized)), "{:?}", result.err());
        assert_eq!(members(&hear), ["CreateUpdateMonitor", "Update", "Close"]);
        assert!(dir.argv("xdg-open").is_none(), "no bundle opened");
    }
}
