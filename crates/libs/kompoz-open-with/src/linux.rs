//! (stage 21) "Open with" on Linux ([`DesktopApps`]): the apps of the desktop's `.desktop` files and `mimeapps.list`
//! files ([`mimeapps`](crate::mimeapps)) for a type and its parents in the shared MIME database (kompoz-mime's), an
//! app started by its `Exec` line ([`desktop_entry`](crate::desktop_entry)) — in a terminal where it says
//! `Terminal=true`, in its `Path`, over D-Bus where it is `DBusActivatable` (`org.freedesktop.Application.Open`,
//! its `Exec` line where that fails) —, "make default" in the user's `mimeapps.list`, and the desktop portal's app
//! chooser (`org.freedesktop.portal.OpenURI.OpenFile` with `ask`, the file passed as a descriptor). Inside a sandbox
//! (Flatpak: `/.flatpak-info`; Snap: `$SNAP`) the host's apps and lists can't be read: the portal's chooser only.

use crate::desktop_entry::{self, EntryLocale, file_uri, find_program};
use crate::mimeapps::{self, Apps, XdgDirs};
use crate::{AppInfo, OpenWithBackend, OpenWithError, OpenWithFeature};
use kompoz_platform_sys::linux::dbus::{Connection, MatchRule, Message, MessageType, Type, Value};
use std::os::fd::AsFd;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const OPEN_URI: &str = "org.freedesktop.portal.OpenURI";
const REQUEST: &str = "org.freedesktop.portal.Request";
const APPLICATION: &str = "org.freedesktop.Application";
/// How long the portal or a D-Bus activated app may take to answer a call (the bus may start them).
const CALL_TIMEOUT: Duration = Duration::from_secs(25);

/// The desktop's apps (the XDG directories of the environment, or a test's), the session bus (or a test's), whether
/// the app is sandboxed.
#[derive(Clone, Debug)]
pub struct DesktopApps {
    dirs: XdgDirs,
    /// The bus's address (none: the session's); `Some("")`: no bus at all.
    bus: Option<String>,
    sandboxed: bool,
    locale: Option<EntryLocale>,
    path: Vec<PathBuf>,
    /// Whether the portal's chooser is there (asked once).
    chooser: std::sync::Arc<OnceLock<bool>>,
}

/// Whether this process runs in a Flatpak or a Snap sandbox.
pub fn is_sandboxed() -> bool {
    Path::new("/.flatpak-info").exists() || std::env::var_os("SNAP").is_some()
}

impl DesktopApps {
    /// The session's: the environment's directories, desktop, locale and `PATH`, the session bus.
    pub fn session() -> DesktopApps {
        DesktopApps {
            dirs: XdgDirs::from_env(),
            bus: None,
            sandboxed: is_sandboxed(),
            locale: EntryLocale::from_env(),
            path: desktop_entry::env_path(),
            chooser: Default::default(),
        }
    }

    /// A test's: these directories (not sandboxed), this bus (none: no portal, no D-Bus activation), this locale,
    /// programs looked for in `path`.
    pub fn at(dirs: XdgDirs, bus: Option<String>, locale: Option<EntryLocale>, path: Vec<PathBuf>) -> DesktopApps {
        let bus = Some(bus.unwrap_or_default());
        DesktopApps { dirs, bus, sandboxed: false, locale, path, chooser: Default::default() }
    }

    /// As if sandboxed (a test's).
    pub fn sandboxed(mut self, sandboxed: bool) -> DesktopApps {
        self.sandboxed = sandboxed;
        self
    }

    fn connect(&self) -> Option<Connection> {
        match self.bus.as_deref() {
            Some("") => None,
            Some(a) => Connection::open(a).ok(),
            None => Connection::session().ok(),
        }
    }

    /// `mime_type` and its parents, the nearest first (bytes of no kind left out, but where it is the type).
    fn types_of(mime_type: &str) -> Vec<String> {
        let mut types = vec![mime_type.to_string()];
        let mut i = 0;
        while i < types.len() && types.len() < 32 {
            for p in kompoz_mime::mime_type_parents(&types[i]) {
                if !types.contains(&p) && p != kompoz_mime::OCTET_STREAM {
                    types.push(p);
                }
            }
            i += 1;
        }
        types
    }

    /// Whether the desktop portal has an app chooser (its OpenURI of version 3 or later: `ask`).
    fn has_chooser(&self) -> bool {
        *self.chooser.get_or_init(|| {
            let Some(mut bus) = self.connect() else { return false };
            bus.get_property(PORTAL, PORTAL_PATH, OPEN_URI, "version", Duration::from_secs(5))
                .ok()
                .and_then(|v| v.as_u32())
                .is_some_and(|v| v >= 3)
                && bus.passes_fds()
        })
    }

    fn app(&self, app_id: &str) -> Result<(Apps, String), OpenWithError> {
        let apps = Apps::scan(&self.dirs, &self.path);
        match apps.get(app_id) {
            Some(_) => Ok((apps, app_id.to_string())),
            None => Err(OpenWithError::NoSuchApp(app_id.to_string())),
        }
    }

    /// The app `app_id` asked over D-Bus to open `paths` (`org.freedesktop.Application.Open`): whether it was.
    fn activate(&self, app_id: &str, paths: &[PathBuf]) -> Result<(), String> {
        let name = app_id.strip_suffix(".desktop").unwrap_or(app_id);
        let object = format!("/{}", name.replace('.', "/").replace('-', "_"));
        let mut bus = self.connect().ok_or("no session bus")?;
        let uris = paths.iter().map(|p| Value::str(file_uri(p))).collect();
        let platform_data = Value::dict(Type::String, Type::Variant, Vec::new());
        bus.call_method(
            name,
            &object,
            APPLICATION,
            "Open",
            vec![Value::array(Type::String, uris), platform_data],
            CALL_TIMEOUT,
        )
        .map(|_| ())
        .map_err(|e| e.to_string())
    }

    /// A command, in a terminal where `terminal` (the terminal emulator found: `xdg-terminal-exec`, `$TERMINAL`,
    /// then the common ones).
    fn in_terminal(&self, command: Vec<String>) -> Result<Vec<String>, OpenWithError> {
        let found = |t: &str| find_program(t, &self.path).map(|p| p.to_string_lossy().into_owned());
        if let Some(t) = found("xdg-terminal-exec") {
            return Ok([vec![t], command].concat());
        }
        let own = std::env::var("TERMINAL").ok().filter(|t| !t.is_empty());
        if let Some(t) = own.as_deref().and_then(found) {
            return Ok([vec![t, "-e".to_string()], command].concat());
        }
        for (t, flag) in
            [("konsole", "-e"), ("gnome-terminal", "--"), ("ptyxis", "--"), ("xfce4-terminal", "-x"), ("xterm", "-e")]
        {
            if let Some(t) = found(t) {
                return Ok([vec![t, flag.to_string()], command].concat());
            }
        }
        Err(OpenWithError::Failed("the app runs in a terminal, and no terminal was found".into()))
    }

    /// The portal's chooser for `path` (`OpenFile` with `ask`): its answer.
    fn portal_choose(&self, path: &Path) -> Result<(), OpenWithError> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let failed = |why: String| OpenWithError::Failed(format!("the desktop portal: {why}"));
        let mut bus = self.connect().ok_or_else(|| failed("no session bus".into()))?;
        let file = std::fs::File::open(path).map_err(|e| failed(format!("{}: {e}", path.display())))?;
        // (the Request's path known before the call, its Responses listened to first: see kompoz-filekit's portal)
        let token = format!("kompoz{}_{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed) + 1);
        let sender = bus.unique_name().trim_start_matches(':').replace('.', "_");
        let mut handle = format!("{PORTAL_PATH}/request/{sender}/{token}");
        bus.add_match(&MatchRule::signal().interface(REQUEST).member("Response")).map_err(|e| failed(e.to_string()))?;
        let entry = |k: &str, v: Value| (Value::str(k), Value::variant(v));
        let mut options = vec![entry("handle_token", Value::str(&token)), entry("ask", Value::Boolean(true))];
        if let Ok(t) = std::env::var("XDG_ACTIVATION_TOKEN") {
            options.push(entry("activation_token", Value::str(t)));
        }
        let call = Message::method_call(Some(PORTAL), PORTAL_PATH, Some(OPEN_URI), "OpenFile").with_body(vec![
            Value::str(""),
            Value::UnixFd(0),
            Value::dict(Type::String, Type::Variant, options),
        ]);
        let reply = bus.call_with_fds(call, &[file.as_fd()], CALL_TIMEOUT).map_err(|e| failed(e.to_string()))?;
        if let Some(Value::ObjectPath(p)) = reply.arg(0) {
            handle = p.clone();
        }
        loop {
            match bus.read(None, None) {
                Ok(Some(m)) if m.is_signal(REQUEST, "Response") && m.path.as_deref() == Some(handle.as_str()) => {
                    return match m.arg(0).and_then(Value::as_u32) {
                        Some(0) => Ok(()),
                        Some(1) => Err(OpenWithError::Cancelled),
                        _ => Err(failed("the app chooser failed".into())),
                    };
                }
                Ok(Some(call)) if call.kind == MessageType::MethodCall => {
                    let _ = bus.answer_peer(&call);
                }
                Ok(_) => {}
                Err(e) => return Err(failed(e.to_string())),
            }
        }
    }
}

/// `command` started, on its own (its process group; the activation tokens of this app's start not handed on),
/// in `dir`; its end waited for on a thread of its own.
fn spawn(command: &[String], dir: Option<&str>) -> Result<(), OpenWithError> {
    let Some((program, args)) = command.split_first() else {
        return Err(OpenWithError::Failed("an empty command".into()));
    };
    let mut c = Command::new(program);
    c.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .env_remove("XDG_ACTIVATION_TOKEN")
        .env_remove("DESKTOP_STARTUP_ID")
        .process_group(0);
    if let Some(d) = dir.filter(|d| Path::new(d).is_dir()) {
        c.current_dir(d);
    }
    let mut child = c.spawn().map_err(|e| OpenWithError::Failed(format!("{program}: {e}")))?;
    let _ = std::thread::Builder::new().name("kompoz-open-with-child".into()).spawn(move || child.wait());
    Ok(())
}

impl OpenWithBackend for DesktopApps {
    fn is_available(&self, feature: OpenWithFeature) -> bool {
        match feature {
            OpenWithFeature::AppsFor | OpenWithFeature::OpenWith | OpenWithFeature::SetDefault => !self.sandboxed,
            OpenWithFeature::ChooseApp => self.has_chooser(),
        }
    }

    fn apps_for(&self, _: Option<&Path>, mime_type: &str) -> Result<Vec<AppInfo>, OpenWithError> {
        if self.sandboxed {
            return Err(OpenWithError::Unsupported);
        }
        let apps = Apps::scan(&self.dirs, &self.path);
        let (list, default) = apps.for_types(&DesktopApps::types_of(mime_type));
        let infos = list
            .into_iter()
            .map(|a| AppInfo {
                id: a.id.clone(),
                name: a.name(self.locale.as_ref()),
                icon: a.icon(),
                is_default: default.is_some_and(|d| d.id == a.id),
            })
            .collect();
        Ok(crate::default_first(infos))
    }

    fn open_with(&self, app_id: &str, paths: &[PathBuf], _: &[String]) -> Result<(), OpenWithError> {
        if self.sandboxed {
            return Err(OpenWithError::Unsupported);
        }
        let (apps, id) = self.app(app_id)?;
        let app = apps.get(&id).expect("found");
        let has_exec = app.entry.raw("Exec").is_some();
        if app.entry.boolean("DBusActivatable") {
            match self.activate(&id, paths) {
                Ok(()) => return Ok(()),
                Err(why) if !has_exec => return Err(OpenWithError::Failed(why)),
                Err(_) => {} // (its Exec line then)
            }
        }
        let name = app.name(self.locale.as_ref());
        let commands = app.entry.commands(paths, &name, &app.file).map_err(OpenWithError::Failed)?;
        let dir = app.entry.string("Path");
        for mut command in commands {
            // (its program by name looked for in this backend's PATH)
            if let Some(found) = command.first().filter(|p| !p.contains('/')).and_then(|p| find_program(p, &self.path))
            {
                command[0] = found.to_string_lossy().into_owned();
            }
            let command = if app.entry.boolean("Terminal") { self.in_terminal(command)? } else { command };
            spawn(&command, dir.as_deref())?;
        }
        Ok(())
    }

    fn choose_app_for(&self, path: &Path, _: &str) -> Result<(), OpenWithError> {
        if !self.has_chooser() {
            return Err(OpenWithError::Unsupported);
        }
        self.portal_choose(path)
    }

    fn set_default_app(&self, app_id: &str, mime_type: &str) -> Result<(), OpenWithError> {
        if self.sandboxed {
            return Err(OpenWithError::Unsupported);
        }
        self.app(app_id)?;
        mimeapps::set_default(&self.dirs, app_id, mime_type)
            .map_err(|e| OpenWithError::Failed(format!("{}: {e}", self.dirs.user_list().display())))
    }
}
