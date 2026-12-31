//! (Linux) polkit's privileged runs ([`Polkit`]): a program run as root by `pkexec` (the system's, found in the
//! system's folders alone), which takes the action whose `org.freedesktop.policykit.exec.path` is the program and has
//! the desktop's authentication agent ask the user, its exit code `126` where the user wasn't authorized (or dismissed
//! the prompt) and `127` where no agent could ask; polkit's authority (`org.freedesktop.PolicyKit1` on the system
//! bus) asked `CheckAuthorization` of an action for this app's connection. The action's file the app's package
//! installs is kompoz-api-index's `App::polkit_policy`'s (made from the app's manifest).

use crate::{Authorization, HelperOutput, PrivilegedBackend, PrivilegedError, PrivilegedFeature};
use kompoz_platform_sys::linux::dbus::{Connection, Message, MessageType, Type, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

const POLKIT: &str = "org.freedesktop.PolicyKit1";
const PATH: &str = "/org/freedesktop/PolicyKit1/Authority";
const AUTHORITY: &str = "org.freedesktop.PolicyKit1.Authority";
/// CheckAuthorization's AllowUserInteraction.
const ALLOW_USER_INTERACTION: u32 = 1;
/// How long polkit may take to answer without asking the user (it is started as it is first asked).
const QUICK: Duration = Duration::from_secs(10);
/// How long the prompt may stay up.
const PROMPT: Duration = Duration::from_secs(60 * 30);

/// The system's folders `pkexec` is looked for in (never the user's `PATH`: what runs as root is the system's own).
const SYSTEM_PATH: [&str; 4] = ["/usr/bin", "/bin", "/usr/local/bin", "/usr/sbin"];

/// Whether the process runs in a sandbox (Flatpak, Snap), where nothing runs as root.
pub fn is_sandboxed() -> bool {
    Path::new("/.flatpak-info").exists() || std::env::var_os("SNAP").is_some()
}

/// polkit, through a `pkexec` and the authority of a bus.
#[derive(Clone, Debug)]
pub struct Polkit {
    pkexec: PathBuf,
    /// The bus polkit's authority is on (the system bus's address).
    bus: String,
}

impl Polkit {
    /// Through `pkexec` (a test's stand-in) and the authority on the bus at `bus`.
    pub fn at(pkexec: impl Into<PathBuf>, bus: impl Into<String>) -> Polkit {
        Polkit { pkexec: pkexec.into(), bus: bus.into() }
    }

    /// The system's: its `pkexec`, the system bus; none in a sandbox or where there is no `pkexec`.
    pub fn system() -> Option<Polkit> {
        use std::os::unix::fs::PermissionsExt;
        if is_sandboxed() {
            return None;
        }
        let pkexec = SYSTEM_PATH
            .iter()
            .map(|d| Path::new(d).join("pkexec"))
            .find(|p| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0))?;
        Some(Polkit::at(pkexec, kompoz_platform_sys::linux::dbus::system_bus_address()))
    }
}

/// CheckAuthorization's `(is_authorized, is_challenge, details)` as an answer.
fn authorization_of(result: Option<&Value>) -> Authorization {
    let fields = result.and_then(Value::fields).unwrap_or_default();
    let flag = |i: usize| fields.get(i).and_then(Value::as_bool) == Some(true);
    if flag(0) {
        Authorization::Authorized
    } else if flag(1) {
        Authorization::AuthenticationRequired
    } else {
        Authorization::NotAuthorized
    }
}

impl PrivilegedBackend for Polkit {
    fn is_available(&self, _: PrivilegedFeature) -> bool {
        true
    }

    fn run(&self, program: &Path, args: &[String], input: &[u8]) -> Result<HelperOutput, PrivilegedError> {
        let failed = |e: std::io::Error| PrivilegedError::Failed(format!("{}: {e}", self.pkexec.display()));
        let mut child = Command::new(&self.pkexec)
            .arg(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(failed)?;
        // (its input written on a thread of its own: a helper that writes before it reads all of it never waits)
        let writer = child.stdin.take().map(|mut stdin| {
            let input = input.to_vec();
            std::thread::spawn(move || {
                let _ = stdin.write_all(&input);
            })
        });
        let out = child.wait_with_output().map_err(failed)?;
        if let Some(w) = writer {
            let _ = w.join();
        }
        let output =
            HelperOutput { exit_code: out.status.code().unwrap_or(-1), stdout: out.stdout, stderr: out.stderr };
        // (pkexec's own: 126 not authorized or dismissed, 127 no agent or not authenticated; the helper's other codes
        // are its own)
        match output.exit_code {
            126 => Err(PrivilegedError::NotAuthorized),
            127 => Err(PrivilegedError::NoAgent),
            _ => Ok(output),
        }
    }

    fn check(&self, action_id: &str, interactive: bool) -> Result<Authorization, PrivilegedError> {
        static COUNT: AtomicU32 = AtomicU32::new(1);
        let failed = |e: kompoz_platform_sys::linux::dbus::Error| PrivilegedError::Failed(e.to_string());
        let mut bus = Connection::open(&self.bus).map_err(failed)?;
        let id = format!("kompoz-privileged-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
        let name = Value::variant(Value::str(bus.unique_name()));
        let subject = Value::dict(Type::String, Type::Variant, vec![(Value::str("name"), name)]);
        let call = Message::method_call(Some(POLKIT), PATH, Some(AUTHORITY), "CheckAuthorization").with_body(vec![
            Value::Struct(vec![Value::str("system-bus-name"), subject]),
            Value::str(action_id),
            Value::dict(Type::String, Type::String, Vec::new()), // (details: only a trusted caller may give any)
            Value::Uint32(if interactive { ALLOW_USER_INTERACTION } else { 0 }),
            Value::str(&id),
        ]);
        let reply = match bus.call(call, if interactive { PROMPT } else { QUICK }) {
            Ok(reply) => reply,
            Err(e) if e.remote_name().is_some_and(|n| n.ends_with("Error.NotAuthorized")) => {
                return Ok(Authorization::NotAuthorized);
            }
            Err(e) if e.remote_name().is_some_and(|n| n.ends_with(".ServiceUnknown")) => {
                return Err(PrivilegedError::NoAgent);
            }
            Err(e) => return Err(failed(e)),
        };
        if reply.kind == MessageType::Error {
            return Err(PrivilegedError::Failed(reply.error_text()));
        }
        match authorization_of(reply.arg(0)) {
            // (still a challenge though the user could be asked: no agent to ask them)
            Authorization::AuthenticationRequired if interactive => Err(PrivilegedError::NoAgent),
            answer => Ok(answer),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polkits_answers() {
        let result = |yes, challenge| Value::Struct(vec![Value::Boolean(yes), Value::Boolean(challenge)]);
        assert_eq!(authorization_of(Some(&result(true, false))), Authorization::Authorized);
        assert_eq!(authorization_of(Some(&result(false, true))), Authorization::AuthenticationRequired);
        assert_eq!(authorization_of(Some(&result(false, false))), Authorization::NotAuthorized);
        assert_eq!(authorization_of(None), Authorization::NotAuthorized);
    }
}
