//! (stage 21) A wake lock on Linux ([`SleepInhibitor`]): logind's sleep inhibitor on the system bus
//! (`org.freedesktop.login1.Manager.Inhibit("sleep", who, why, "block")`, what `systemd-inhibit` takes; elogind
//! answers the same), held as the file descriptor it gives — closed, it is released, and logind lets the system
//! sleep again; inside a sandbox (Flatpak: `/.flatpak-info`; Snap: `$SNAP`), or where logind doesn't answer, the
//! desktop portal's (`org.freedesktop.portal.Inhibit.Inhibit` with the suspend flag on the session bus), held as its
//! request, closed (`org.freedesktop.portal.Request.Close`) to release it, its connection kept open meanwhile (the
//! portal drops what a caller gone held).

use crate::{HeldWakeLock, WakeLockBackend, WakeLockError};
use kompoz_platform_sys::linux::dbus::{Connection, Message, Type, Value};
use std::os::fd::OwnedFd;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// logind's name, object and interface.
pub const LOGIND: &str = "org.freedesktop.login1";
pub const LOGIND_PATH: &str = "/org/freedesktop/login1";
pub const LOGIND_MANAGER: &str = "org.freedesktop.login1.Manager";
/// The desktop portal's.
pub const PORTAL: &str = "org.freedesktop.portal.Desktop";
pub const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
pub const INHIBIT: &str = "org.freedesktop.portal.Inhibit";
pub const REQUEST: &str = "org.freedesktop.portal.Request";
/// The portal's flag of what is inhibited: suspend (1 logout, 2 user switch, 4 suspend, 8 idle).
pub const SUSPEND: u32 = 4;
/// How long logind or the portal may take to answer.
const TIMEOUT: Duration = Duration::from_secs(10);

/// The system bus's address: `DBUS_SYSTEM_BUS_ADDRESS`, else the standard socket's.
pub fn system_bus_address() -> String {
    std::env::var("DBUS_SYSTEM_BUS_ADDRESS")
        .ok()
        .filter(|a| !a.is_empty())
        .unwrap_or_else(|| "unix:path=/run/dbus/system_bus_socket;unix:path=/var/run/dbus/system_bus_socket".into())
}

/// Whether this process runs in a Flatpak or a Snap sandbox.
pub fn is_sandboxed() -> bool {
    Path::new("/.flatpak-info").exists() || std::env::var_os("SNAP").is_some()
}

/// Linux's wake lock: logind on the system bus, else the portal on the session bus.
#[derive(Clone, Debug)]
pub struct SleepInhibitor {
    /// The system bus's address (none: no logind asked).
    system: Option<String>,
    /// The session bus's address (none: no portal asked).
    session: Option<String>,
    /// The app's name, the inhibitor's `who`.
    who: String,
}

impl SleepInhibitor {
    /// The session's: logind on the system bus unless sandboxed (a sandbox doesn't see it), the portal on the
    /// session bus.
    pub fn session() -> SleepInhibitor {
        SleepInhibitor {
            system: (!is_sandboxed()).then(system_bus_address),
            session: kompoz_platform_sys::linux::dbus::session_bus_address(),
            who: kompoz_platform_sys::system::app_name(),
        }
    }

    /// A test's: logind looked for on the bus at `system`, the portal on the bus at `session` (none: not asked), the
    /// inhibitor's `who`.
    pub fn at(system: Option<&str>, session: Option<&str>, who: &str) -> SleepInhibitor {
        SleepInhibitor { system: system.map(String::from), session: session.map(String::from), who: who.into() }
    }

    /// logind's sleep inhibitor for `why`: its file descriptor.
    fn logind(&self, address: &str, why: &str) -> Result<OwnedFd, String> {
        let mut bus = Connection::open(address).map_err(|e| e.to_string())?;
        let call = Message::method_call(Some(LOGIND), LOGIND_PATH, Some(LOGIND_MANAGER), "Inhibit").with_body(vec![
            Value::str("sleep"),
            Value::str(&self.who),
            Value::str(why),
            Value::str("block"),
        ]);
        let reply = bus.call(call, TIMEOUT).map_err(|e| e.to_string())?;
        let index = match reply.arg(0) {
            Some(Value::UnixFd(i)) => *i as usize,
            _ => return Err("logind's Inhibit gave no file descriptor".into()),
        };
        bus.take_fds(&reply).into_iter().nth(index).ok_or_else(|| "logind's file descriptor didn't come".into())
    }

    /// The portal's suspend inhibitor for `why`: its connection and request.
    fn portal(&self, address: &str, why: &str) -> Result<PortalHeld, String> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let mut bus = Connection::open(address).map_err(|e| e.to_string())?;
        let token = format!("kompoz{}_{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed) + 1);
        let entry = |k: &str, v: Value| (Value::str(k), Value::variant(v));
        let options = Value::dict(
            Type::String,
            Type::Variant,
            vec![entry("handle_token", Value::str(&token)), entry("reason", Value::str(why))],
        );
        let call = Message::method_call(Some(PORTAL), PORTAL_PATH, Some(INHIBIT), "Inhibit").with_body(vec![
            Value::str(""),
            Value::Uint32(SUSPEND),
            options,
        ]);
        let reply = bus.call(call, TIMEOUT).map_err(|e| e.to_string())?;
        let request = match reply.arg(0) {
            Some(Value::ObjectPath(p)) => p.clone(),
            _ => return Err("the portal's Inhibit gave no request".into()),
        };
        Ok(PortalHeld { bus: Mutex::new(bus), request })
    }
}

/// logind's inhibitor: its file descriptor, closed as it is dropped.
struct LogindHeld(#[allow(dead_code)] OwnedFd);

impl HeldWakeLock for LogindHeld {}

/// The portal's inhibitor: its request, closed as it is dropped (its connection with it).
struct PortalHeld {
    bus: Mutex<Connection>,
    request: String,
}

impl HeldWakeLock for PortalHeld {}

impl Drop for PortalHeld {
    fn drop(&mut self) {
        let bus = self.bus.get_mut().unwrap_or_else(|e| e.into_inner());
        let close = Message::method_call(Some(PORTAL), &self.request, Some(REQUEST), "Close");
        let _ = bus.call(close, TIMEOUT);
    }
}

impl WakeLockBackend for SleepInhibitor {
    fn is_available(&self) -> bool {
        self.system.is_some() || self.session.is_some()
    }

    fn acquire(&self, reason: &str) -> Result<Box<dyn HeldWakeLock>, WakeLockError> {
        let mut why = Vec::new();
        if let Some(system) = &self.system {
            match self.logind(system, reason) {
                Ok(fd) => return Ok(Box::new(LogindHeld(fd))),
                Err(e) => why.push(format!("logind: {e}")),
            }
        }
        if let Some(session) = &self.session {
            match self.portal(session, reason) {
                Ok(held) => return Ok(Box::new(held)),
                Err(e) => why.push(format!("the desktop portal: {e}")),
            }
        }
        if why.is_empty() {
            return Err(WakeLockError::Unsupported);
        }
        Err(WakeLockError::Failed(format!("the system can't be kept awake ({})", why.join("; "))))
    }
}
