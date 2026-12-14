//! (stage 19) An app of a single instance (`App::single_instance`): as it starts, the app claims its id
//! ([`claim`]); the first launch keeps it and listens, a later one hands its command line, the directory it was
//! started in and its activation token to the first and ends. What the first hears is queued here from any thread
//! ([`deliver`]: its listener's, Android's new intents, macOS's reopen and URLs), the root host woken; the app core
//! takes it at its next frame ([`take`]) and gives it to the app (`KompozHost::second_instance`), the window brought to
//! the front first, an address among the arguments opened as a deep link.
//!
//! How the launches find each other, by platform:
//! - Linux: the session bus — the app's id as a well-known name (`org.freedesktop.Application`'s `Activate` and
//!   `Open` served too, as the desktop's D-Bus activation calls them, and KompozR's own `CommandLine`); without a
//!   session bus an abstract Unix socket of the user's ([`linux`]).
//! - macOS: a Unix socket in the user's temporary directory, a lock file keeping two first launches apart; a bundle
//!   opened again isn't launched again by the system at all: its reopen and its URLs are delivered here by the app's
//!   delegate.
//! - Windows: a named mutex of the session (who holds it is the first) and a named pipe it reads; a later launch lets
//!   the first take the foreground (`AllowSetForegroundWindow`) before it writes ([`crate::windows`]' own module).
//! - Android: the system keeps one activity (the manifest's `launchMode`); its new intents are delivered here.
//! - The web: none (each tab its own app).
//!
//! The launch on the wire (the socket's, the pipe's): [`encode`]d as a magic, then each string's length (u32, little
//! endian) and bytes: the arguments' count and each argument, the directory, the token (empty: none).

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) mod unix_socket;

use kompoz_ui::HostHandle;
use kompoz_ui::single_instance::SecondInstance;
use std::sync::Mutex;

/// What the wire's message starts with.
const MAGIC: &[u8; 8] = b"KOMPOZI1";
/// The longest message read (a command line is far shorter).
#[cfg_attr(not(any(target_os = "linux", target_os = "macos", windows)), allow(dead_code))]
pub(crate) const MAX_MESSAGE: usize = 1 << 20;

/// The launches heard, until the app core takes them.
static INCOMING: Mutex<Vec<SecondInstance>> = Mutex::new(Vec::new());
/// The root's host, woken as one comes.
static ROOT: Mutex<Option<HostHandle>> = Mutex::new(None);

/// What the claim of the app's id found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Claim {
    /// This is the first launch: it runs, and hears the later ones.
    First,
    /// Another runs: this launch was handed to it; this one ends.
    HandedOver,
}

/// The root host of the app (its core as it starts): woken as a launch comes; one heard before it was there is
/// taken at its first frame.
pub(crate) fn set_root(root: HostHandle) {
    *ROOT.lock().unwrap_or_else(|e| e.into_inner()) = Some(root);
}

/// A later launch heard (from any thread): queued for the app core, its root host woken.
pub fn deliver(instance: SecondInstance) {
    INCOMING.lock().unwrap_or_else(|e| e.into_inner()).push(instance);
    let root = ROOT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(root) = root {
        root.wake();
    }
}

/// The launches heard since (the app core's, at each frame of its root).
pub fn take() -> Vec<SecondInstance> {
    std::mem::take(&mut *INCOMING.lock().unwrap_or_else(|e| e.into_inner()))
}

/// This launch, as the first is told it: `args` (the program first), the directory it runs in, its activation token
/// (Wayland's `XDG_ACTIVATION_TOKEN`, else X11's `DESKTOP_STARTUP_ID`: the launcher's, taken from the environment so
/// that nothing started by the app inherits it).
pub fn this_launch(args: &[String]) -> SecondInstance {
    let cwd = std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    let token = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|v| !v.trim().is_empty()));
    SecondInstance { args: args.to_vec(), cwd, activation_token: token }
}

/// Claims the app's id `app_id` for this launch (`args`: its command line): [`Claim::First`] where none runs (or the
/// platform has no way to tell: Android, the web — and wherever the claim fails, logged), the later launches then
/// heard through [`deliver`]; [`Claim::HandedOver`] where one runs and was told this launch.
pub fn claim(app_id: &str, args: &[String]) -> Claim {
    let launch = this_launch(args);
    #[cfg(target_os = "linux")]
    return linux::claim(app_id, &launch);
    #[cfg(target_os = "macos")]
    return unix_socket::claim_path(app_id, &launch);
    #[cfg(windows)]
    return crate::windows::single_instance::claim(app_id, &launch);
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        let _ = (app_id, launch);
        Claim::First
    }
}

/// `instance` on the wire.
pub fn encode(instance: &SecondInstance) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    let mut put = |s: &[u8]| {
        out.extend_from_slice(&(s.len() as u32).to_le_bytes());
        out.extend_from_slice(s);
    };
    put(&(instance.args.len() as u32).to_le_bytes());
    for a in &instance.args {
        put(a.as_bytes());
    }
    put(instance.cwd.as_bytes());
    put(instance.activation_token.as_deref().unwrap_or("").as_bytes());
    out
}

/// A launch read from the wire; none if it isn't one.
pub fn decode(bytes: &[u8]) -> Option<SecondInstance> {
    let mut rest = bytes.strip_prefix(MAGIC.as_slice())?;
    let count = u32::from_le_bytes(field(&mut rest)?.try_into().ok()?) as usize;
    let mut args = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        args.push(String::from_utf8_lossy(field(&mut rest)?).into_owned());
    }
    let cwd = String::from_utf8_lossy(field(&mut rest)?).into_owned();
    let token = String::from_utf8_lossy(field(&mut rest)?).into_owned();
    Some(SecondInstance { args, cwd, activation_token: Some(token).filter(|t| !t.is_empty()) })
}

/// The next field of `rest` (its length, then its bytes), taken off it.
fn field<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
    let n = u32::from_le_bytes(rest.get(..4)?.try_into().ok()?) as usize;
    let s = rest.get(4..4usize.checked_add(n)?)?;
    *rest = &rest[4 + n..];
    Some(s)
}

/// The name an app's id gives a launch's channel (a pipe's, a socket's): its characters other than letters, digits,
/// `.`, `-` and `_` as `_`, at most 100 of them.
#[cfg_attr(not(any(target_os = "linux", target_os = "macos", windows)), allow(dead_code))]
pub(crate) fn channel_name(app_id: &str) -> String {
    let name: String = app_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .take(100)
        .collect();
    if name.is_empty() { "kompozr".into() } else { name }
}

/// What keeps the tests that take the launches heard from taking each other's.
#[cfg(test)]
pub(crate) static TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    /// A launch goes over the wire as it is (an argument with a newline, an empty one, no token); what isn't one is
    /// refused.
    #[test]
    fn a_launch_goes_over_the_wire_as_it_is() {
        let launch = SecondInstance {
            args: vec!["app".into(), "two\nlines".into(), String::new(), "kompoz://item/42".into()],
            cwd: "/home/ü".into(),
            activation_token: Some("kwin-123_TIME42".into()),
        };
        assert_eq!(decode(&encode(&launch)), Some(launch.clone()));
        let none = SecondInstance { activation_token: None, ..launch };
        assert_eq!(decode(&encode(&none)), Some(none.clone()));
        let bytes = encode(&none);
        assert_eq!(decode(&bytes[..bytes.len() - 1]), None);
        assert_eq!(decode(b"something else"), None);
        assert_eq!(decode(&[]), None);
    }

    /// Launches heard on other threads wait for the app core, in order.
    #[test]
    fn launches_wait_for_the_app_core() {
        let _serial = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        take();
        let a = SecondInstance { args: vec!["a".into()], ..Default::default() };
        let b = SecondInstance { args: vec!["b".into()], ..Default::default() };
        let a2 = a.clone();
        std::thread::spawn(move || deliver(a2)).join().unwrap();
        deliver(b.clone());
        assert_eq!(take(), vec![a, b]);
        assert!(take().is_empty());
    }

    #[test]
    fn channel_names_keep_to_safe_characters() {
        assert_eq!(channel_name("dev.kompozr.showcase"), "dev.kompozr.showcase");
        assert_eq!(channel_name("my app/ü"), "my_app__");
        assert_eq!(channel_name(""), "kompozr");
    }
}
