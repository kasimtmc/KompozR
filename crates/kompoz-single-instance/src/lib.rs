//! How a desktop app's launches find each other, a KompozR library (stage 19; its own crate from stage 20): the
//! claim of `App::single_instance`. As the app starts it claims its id ([`claim`]); the first launch keeps it and
//! listens, a later one hands its command line, the directory it was started in and its activation token to the first
//! and ends. What the first hears goes to the core's queue
//! ([`deliver`](kompoz_ui::single_instance::deliver)), which the app core gives to the app.
//!
//! (stage 20 U2) A KompozR library: the umbrella `kompoz` links it; an app on the crates directly names it once:
//! `kompoz_platform::link_libraries!(kompoz_single_instance);`. It sets the core's claim
//! ([`set_single_instance_claim`](kompoz_ui::single_instance::set_single_instance_claim)) as it registers, before the
//! app claims. The wish, the queue, what the app hears and Android's and a macOS bundle's own ways stay the core's.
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
//! - Android: the system keeps one activity (the manifest's `launchMode`); its new intents are delivered by the core.
//! - The web: none (each tab its own app).
//!
//! The launch on the wire (the socket's, the pipe's): [`encode`]d as a magic, then each string's length (u32, little
//! endian) and bytes: the arguments' count and each argument, the directory, the token (empty: none).

#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) mod unix_socket;
#[cfg(windows)]
mod windows;

pub use kompoz_ui::single_instance::Claim;
use kompoz_ui::single_instance::SecondInstance;
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
use kompoz_ui::single_instance::deliver;

/// The library's registration: the core's claim set, before the app claims (its `App::run`).
fn register() {
    kompoz_ui::single_instance::set_single_instance_claim(Some(claim));
}

kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-single-instance").on_register(register)
);

/// What the wire's message starts with.
const MAGIC: &[u8; 8] = b"KOMPOZI1";
/// The longest message read (a command line is far shorter).
#[cfg_attr(not(any(target_os = "linux", target_os = "macos", windows)), allow(dead_code))]
pub(crate) const MAX_MESSAGE: usize = 1 << 20;

/// Claims the app's id `app_id` for `launch` (the core's claim, set as the library registers): [`Claim::First`] where
/// none runs (or the platform has no way to tell: Android, the web — and wherever the claim fails, logged), the later
/// launches then heard through the core's queue; [`Claim::HandedOver`] where one runs and was told this launch.
pub fn claim(app_id: &str, launch: &SecondInstance) -> Claim {
    #[cfg(target_os = "linux")]
    return linux::claim(app_id, launch);
    #[cfg(target_os = "macos")]
    return unix_socket::claim_path(app_id, launch);
    #[cfg(windows)]
    return crate::windows::claim(app_id, launch);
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

    #[test]
    fn channel_names_keep_to_safe_characters() {
        assert_eq!(channel_name("dev.kompozr.showcase"), "dev.kompozr.showcase");
        assert_eq!(channel_name("my app/ü"), "my_app__");
        assert_eq!(channel_name(""), "kompozr");
    }
}
