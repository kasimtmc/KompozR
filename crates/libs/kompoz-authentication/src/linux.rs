//! (stage 18 D) The authentication prompt on Linux: polkit's, over the system bus. The app's own action
//! (`<app id>.authenticate`: [`action_id`]) asks for the user's own authentication (`auth_self`), shown by the desktop's
//! polkit agent and checked by PAM: the password, or a fingerprint where the distribution's PAM takes one. The action is
//! a file the app's package installs (`cargo xtask package linux` writes it where `[package.metadata.kompoz]` has an
//! `authentication` text, which is what the prompt says: polkit lets no program give a text of its own); without it,
//! or where polkit isn't reached (a Flatpak's sandbox), the prompt isn't available.
//!
//! An action that is there but wouldn't ask the user (`yes`, an administrator's password, a kept authorization) isn't
//! taken: its answer wouldn't say that the user proved it was them.

use crate::{
    AllowedAuthenticators, AuthenticationAnswer, AuthenticationAvailability, AuthenticationCancel,
    AuthenticationFailure, AuthenticationRequest, AuthenticationResult,
};
use kompoz_platform_sys::linux::dbus::{Connection, Message, MessageType, Type, Value};
use kompoz_platform_sys::linux::sys;
use std::os::fd::{AsFd, OwnedFd};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

const POLKIT: &str = "org.freedesktop.PolicyKit1";
const PATH: &str = "/org/freedesktop/PolicyKit1/Authority";
const AUTHORITY: &str = "org.freedesktop.PolicyKit1.Authority";
/// How long polkit may take to list its actions (it is started as it is first asked).
const LIST_TIMEOUT: Duration = Duration::from_secs(10);
/// `implicit_active`: the user's own authentication, each time.
const AUTH_SELF: u32 = 1;
/// CheckAuthorization's AllowUserInteraction.
const ALLOW_USER_INTERACTION: u32 = 1;

/// The app's action (polkit's ids are lower case letters, digits, `.` and `-`).
pub fn action_id(app_id: &str) -> String {
    format!("{}.authenticate", app_id.to_ascii_lowercase().replace('_', "-"))
}

/// The system bus's address.
pub fn system_bus_address() -> String {
    let set = std::env::var("DBUS_SYSTEM_BUS_ADDRESS").ok().filter(|a| !a.is_empty());
    set.unwrap_or_else(|| "unix:path=/run/dbus/system_bus_socket;unix:path=/var/run/dbus/system_bus_socket".into())
}

/// Whether polkit, on the bus at `address`, would ask the user for `action`.
fn asks(bus: &mut Connection, action: &str) -> bool {
    let call =
        Message::method_call(Some(POLKIT), PATH, Some(AUTHORITY), "EnumerateActions").with_body(vec![Value::str("")]);
    let Ok(reply) = bus.call(call, LIST_TIMEOUT) else { return false };
    // a(ssssssuuua{ss}): the id first, implicit_any, implicit_inactive and implicit_active from the seventh
    reply.arg(0).and_then(Value::items).unwrap_or_default().iter().filter_map(Value::fields).any(|a| {
        a.first().and_then(Value::as_str) == Some(action) && a.get(8).and_then(Value::as_u32) == Some(AUTH_SELF)
    })
}

/// [`availability_at`] of the app's own action, on the system bus.
pub fn availability(allowed: AllowedAuthenticators, answer: AuthenticationAnswer<AuthenticationAvailability>) {
    availability_at(system_bus_address(), action_id(&kompoz_platform_sys::system::app_id()), allowed, answer);
}

/// [`authenticate_at`] of the app's own action, on the system bus (its texts are the action's, not the request's).
pub fn authenticate(
    request: &AuthenticationRequest,
    answer: AuthenticationAnswer<AuthenticationResult>,
) -> Option<AuthenticationCancel> {
    let action = action_id(&kompoz_platform_sys::system::app_id());
    authenticate_at(system_bus_address(), action, request.allowed_authenticators, answer)
}

/// Whether the user can be asked, on a thread of its own.
pub fn availability_at(
    address: String,
    action: String,
    allowed: AllowedAuthenticators,
    answer: AuthenticationAnswer<AuthenticationAvailability>,
) {
    // (what the agent asks for is PAM's to say: neither a biometric alone nor the password alone can be asked for)
    if allowed != AllowedAuthenticators::BiometricOrDeviceCredential {
        return answer.give(AuthenticationAvailability::NotAvailable);
    }
    // (a thread that can't start drops the answer: not available)
    let _ = std::thread::Builder::new().name("kompoz-polkit".into()).spawn(move || {
        let there = Connection::open(&address).is_ok_and(|mut bus| asks(&mut bus, &action));
        let (yes, no) = (AuthenticationAvailability::Available, AuthenticationAvailability::NotAvailable);
        answer.give(if there { yes } else { no });
    });
}

/// The prompt, waited for on a thread of its own; what it returns takes it away.
pub fn authenticate_at(
    address: String,
    action: String,
    allowed: AllowedAuthenticators,
    answer: AuthenticationAnswer<AuthenticationResult>,
) -> Option<AuthenticationCancel> {
    let not_available =
        |why: &str| AuthenticationResult::failed(AuthenticationFailure::NotAvailable, format!("kompoz: {why}"));
    if allowed != AllowedAuthenticators::BiometricOrDeviceCredential {
        answer.give(not_available("polkit can't ask for a biometric or the password alone"));
        return None;
    }
    let cancelled = Arc::new(sys::eventfd().ok()?);
    let wake = cancelled.clone();
    let spawned = std::thread::Builder::new().name("kompoz-polkit".into()).spawn(move || {
        let result = match Connection::open(&address) {
            Ok(mut bus) => {
                if asks(&mut bus, &action) {
                    ask(&mut bus, &action, &wake)
                } else {
                    not_available(&format!("polkit has no action {action} asking the user (the app's package's)"))
                }
            }
            Err(e) => not_available(&format!("the system bus: {e}")),
        };
        answer.give(result);
    });
    spawned.ok()?;
    Some(Box::new(move || {
        let _ = sys::eventfd_write(cancelled.as_fd(), 1);
    }))
}

/// polkit asked whether this connection may do `action`, the user asked by the desktop's agent; `cancelled` written
/// takes the prompt away.
fn ask(bus: &mut Connection, action: &str, cancelled: &OwnedFd) -> AuthenticationResult {
    static COUNT: AtomicU32 = AtomicU32::new(1);
    let id = format!("kompoz-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
    let name = Value::variant(Value::str(bus.unique_name()));
    let subject = Value::dict(Type::String, Type::Variant, vec![(Value::str("name"), name)]);
    let call = Message::method_call(Some(POLKIT), PATH, Some(AUTHORITY), "CheckAuthorization").with_body(vec![
        Value::Struct(vec![Value::str("system-bus-name"), subject]),
        Value::str(action),
        Value::dict(Type::String, Type::String, Vec::new()), // (details: only a trusted caller may give any)
        Value::Uint32(ALLOW_USER_INTERACTION),
        Value::str(&id),
    ]);
    let error = |e: String| AuthenticationResult::failed(AuthenticationFailure::Error, e);
    let serial = match bus.send(&call) {
        Ok(serial) => serial,
        Err(e) => return error(e.to_string()),
    };
    loop {
        match bus.read(None, Some(cancelled.as_fd())) {
            Ok(Some(m)) if m.reply_serial == Some(serial) => {
                return match m.kind {
                    MessageType::Error => error(m.error_text()),
                    _ => result_of(m.arg(0)),
                };
            }
            Ok(Some(m)) if m.kind == MessageType::MethodCall => {
                let _ = bus.answer_peer(&m);
            }
            Ok(Some(_)) => {}
            Ok(None) => {
                let cancel = Message::method_call(Some(POLKIT), PATH, Some(AUTHORITY), "CancelCheckAuthorization")
                    .with_body(vec![Value::str(&id)]);
                let _ = bus.call(cancel, LIST_TIMEOUT);
                return AuthenticationResult::Cancelled;
            }
            Err(e) => return error(e.to_string()),
        }
    }
}

/// CheckAuthorization's `(is_authorized, is_challenge, details)`.
fn result_of(result: Option<&Value>) -> AuthenticationResult {
    let fields = result.and_then(Value::fields).unwrap_or_default();
    let flag = |i: usize| fields.get(i).and_then(Value::as_bool) == Some(true);
    if flag(0) {
        return AuthenticationResult::Succeeded;
    }
    if fields.get(2).and_then(|d| d.get("polkit.dismissed")).is_some() {
        return AuthenticationResult::Cancelled;
    }
    // (still a challenge: there was no agent to ask the user)
    if flag(1) {
        let why = "kompoz: the desktop has no polkit authentication agent";
        return AuthenticationResult::failed(AuthenticationFailure::NotAvailable, why);
    }
    AuthenticationResult::failed(AuthenticationFailure::NotRecognized, "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_action_is_the_apps_own() {
        assert_eq!(action_id("dev.Kompozr.my_app"), "dev.kompozr.my-app.authenticate");
    }
}
