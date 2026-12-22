//! (stage 19 E) The secret store on Linux: the Secret Service (`org.freedesktop.secrets` on the session bus: GNOME
//! Keyring, KWallet, KeePassXC), through KompozR's own D-Bus client — no libsecret.
//!
//! A secret is an item of the default collection (the `default` alias: the login keyring) whose attributes are
//! `xdg:schema` = [`SCHEMA`], `service` and `key`, labelled `service: key` (what Seahorse and KWallet show). The
//! secrets cross the bus in the `plain` session: the session bus is the user's own, as the service is (libsecret's
//! encrypted session would need a Diffie-Hellman exchange and AES, crypto KompozR doesn't carry).
//!
//! A locked collection is unlocked by the service's own prompt (the keyring's password), waited for; a cancelled
//! operation dismisses it. Without a default collection one is made (the service asks for its password). No Secret
//! Service on the bus: [`SecretStoreError::Unavailable`]; a Flatpak without `--talk-name=org.freedesktop.secrets`
//! is denied the same way (the Secret portal isn't used: see docs/limits.md).

use crate::{SecretBackend, SecretCancel, SecretStoreError};
use kompoz_platform_sys::linux::dbus::{Connection, Error, MatchRule, Message, MessageType, Type, Value};
use kompoz_platform_sys::linux::sys;
use std::os::fd::AsFd;
use std::sync::Arc;
use std::time::Duration;

const SECRETS: &str = "org.freedesktop.secrets";
const SERVICE_PATH: &str = "/org/freedesktop/secrets";
const SERVICE: &str = "org.freedesktop.Secret.Service";
const COLLECTION: &str = "org.freedesktop.Secret.Collection";
const ITEM: &str = "org.freedesktop.Secret.Item";
const SESSION: &str = "org.freedesktop.Secret.Session";
const PROMPT: &str = "org.freedesktop.Secret.Prompt";
/// The schema KompozR's items carry (libsecret's `xdg:schema` attribute: how its tools and Seahorse group them).
pub const SCHEMA: &str = "dev.kompozr.Secret";
/// No object (a prompt that isn't needed, an alias that isn't set).
const NONE: &str = "/";
/// How long a call may take (the service may be started by the bus as it is first called).
const TIMEOUT: Duration = Duration::from_secs(25);

/// The Secret Service on a bus: the session's, or (a test's) one at an address.
pub struct SecretService {
    address: Option<String>,
    prompts: bool,
}

impl SecretService {
    /// The session bus's.
    pub fn session() -> SecretService {
        SecretService { address: None, prompts: true }
    }

    /// The one on the bus at `address`.
    pub fn at(address: impl Into<String>) -> SecretService {
        SecretService { address: Some(address.into()), prompts: true }
    }

    /// One that never asks the user: a locked collection is [`Locked`](SecretStoreError::Locked), a missing default
    /// collection [`Unavailable`](SecretStoreError::Unavailable).
    pub fn without_prompts(mut self) -> SecretService {
        self.prompts = false;
        self
    }

    fn connect(&self) -> Result<Connection, SecretStoreError> {
        let bus = match &self.address {
            Some(address) => Connection::open(address),
            None => Connection::session(),
        };
        bus.map_err(|e| SecretStoreError::Unavailable(format!("the session bus: {e}")))
    }

    /// `f` with a connection and an open session, the session closed after.
    fn with_session<R>(
        &self,
        cancel: &SecretCancel,
        f: impl FnOnce(&mut Call<'_>) -> Result<R, SecretStoreError>,
    ) -> Result<R, SecretStoreError> {
        let mut bus = self.connect()?;
        let reply = call(
            &mut bus,
            SERVICE_PATH,
            SERVICE,
            "OpenSession",
            vec![Value::str("plain"), Value::variant(Value::str(""))],
        )?;
        let session = path_arg(&reply, 1)?;
        let mut c = Call { bus: &mut bus, session: session.clone(), prompts: self.prompts, cancel };
        let result = f(&mut c);
        let _ = call(&mut bus, &session, SESSION, "Close", vec![]);
        result
    }
}

impl Default for SecretService {
    fn default() -> SecretService {
        SecretService::session()
    }
}

/// An operation's connection and session.
struct Call<'a> {
    bus: &'a mut Connection,
    session: String,
    prompts: bool,
    cancel: &'a SecretCancel,
}

/// What the service's error means.
fn error_of(e: Error) -> SecretStoreError {
    match e.remote_name() {
        Some("org.freedesktop.DBus.Error.ServiceUnknown" | "org.freedesktop.DBus.Error.NameHasNoOwner") => {
            SecretStoreError::Unavailable(format!(
                "no Secret Service ({SECRETS}) on the session bus: GNOME Keyring, KWallet or KeePassXC provide one"
            ))
        }
        Some("org.freedesktop.DBus.Error.AccessDenied") => {
            SecretStoreError::Unavailable(format!("the Secret Service is out of the app's reach: {e}"))
        }
        Some("org.freedesktop.Secret.Error.IsLocked") => SecretStoreError::Locked,
        _ => SecretStoreError::Platform(e.to_string()),
    }
}

fn call(
    bus: &mut Connection,
    path: &str,
    interface: &str,
    member: &str,
    args: Vec<Value>,
) -> Result<Message, SecretStoreError> {
    let message = Message::method_call(Some(SECRETS), path, Some(interface), member).with_body(args);
    bus.call(message, TIMEOUT).map_err(error_of)
}

fn path_arg(reply: &Message, i: usize) -> Result<String, SecretStoreError> {
    let path = reply.arg(i).map(Value::unwrap_variants).and_then(Value::as_str);
    path.map(String::from).ok_or_else(|| SecretStoreError::Platform(format!("{:?}'s reply", reply.member)))
}

/// An `ao` argument's paths.
fn paths(value: Option<&Value>) -> Vec<String> {
    let items = value.map(Value::unwrap_variants).and_then(Value::items).unwrap_or_default();
    items.iter().filter_map(Value::as_str).map(String::from).collect()
}

fn bytes(b: &[u8]) -> Value {
    Value::array(Type::Byte, b.iter().map(|b| Value::Byte(*b)).collect())
}

fn object_paths(p: &[String]) -> Value {
    Value::array(Type::ObjectPath, p.iter().map(Value::path).collect())
}

/// The attributes a secret is found by.
pub fn attributes(service: &str, key: &str) -> Value {
    let entries = [("xdg:schema", SCHEMA), ("service", service), ("key", key)];
    let entries = entries.into_iter().map(|(k, v)| (Value::str(k), Value::str(v))).collect();
    Value::dict(Type::String, Type::String, entries)
}

impl Call<'_> {
    fn call(
        &mut self,
        path: &str,
        interface: &str,
        member: &str,
        args: Vec<Value>,
    ) -> Result<Message, SecretStoreError> {
        call(self.bus, path, interface, member, args)
    }

    /// The service's prompt at `path` shown and waited for: what it completed with, or
    /// [`UserCanceled`](SecretStoreError::UserCanceled) if the user dismissed it (or the operation was cancelled);
    /// without prompts, `refused`.
    fn prompt(&mut self, path: &str, refused: SecretStoreError) -> Result<Value, SecretStoreError> {
        if !self.prompts {
            return Err(refused);
        }
        let platform = |e: std::io::Error| SecretStoreError::Platform(e.to_string());
        let wake = Arc::new(sys::eventfd().map_err(platform)?);
        let woken = wake.clone();
        self.cancel.on_cancel(move || {
            let _ = sys::eventfd_write(woken.as_fd(), 1);
        });
        let rule = MatchRule::signal().path(path).interface(PROMPT).member("Completed");
        self.bus.add_match(&rule).map_err(error_of)?;
        // (the window the prompt belongs to: none, the service's own)
        let shown = self.call(path, PROMPT, "Prompt", vec![Value::str("")]);
        let result = shown.and_then(|_| {
            loop {
                match self.bus.read(None, Some(wake.as_fd())) {
                    Ok(Some(m)) if m.is_signal(PROMPT, "Completed") && m.path.as_deref() == Some(path) => {
                        let dismissed = m.arg(0).and_then(Value::as_bool).unwrap_or(true);
                        break if dismissed {
                            Err(SecretStoreError::UserCanceled)
                        } else {
                            Ok(m.arg(1).map(|v| v.unwrap_variants().clone()).unwrap_or(Value::str("")))
                        };
                    }
                    Ok(Some(m)) if m.kind == MessageType::MethodCall => {
                        let _ = self.bus.answer_peer(&m);
                    }
                    Ok(Some(_)) => {}
                    // (woken: the operation was cancelled)
                    Ok(None) => {
                        let _ = self.call(path, PROMPT, "Dismiss", vec![]);
                        break Err(SecretStoreError::UserCanceled);
                    }
                    Err(e) => break Err(error_of(e)),
                }
            }
        });
        let _ = self.bus.remove_match(&rule);
        result
    }

    /// `objects` unlocked (the service's prompt if it asks for one): whether all of them are.
    fn unlock(&mut self, objects: &[String]) -> Result<(), SecretStoreError> {
        let reply = self.call(SERVICE_PATH, SERVICE, "Unlock", vec![object_paths(objects)])?;
        let mut unlocked = paths(reply.arg(0));
        let prompt = path_arg(&reply, 1)?;
        if prompt != NONE {
            unlocked.extend(paths(Some(&self.prompt(&prompt, SecretStoreError::Locked)?)));
        }
        if objects.iter().all(|o| unlocked.contains(o)) { Ok(()) } else { Err(SecretStoreError::Locked) }
    }

    /// The default collection, unlocked; made if there is none.
    fn default_collection(&mut self) -> Result<String, SecretStoreError> {
        let reply = self.call(SERVICE_PATH, SERVICE, "ReadAlias", vec![Value::str("default")])?;
        let mut collection = path_arg(&reply, 0)?;
        if collection == NONE {
            let label = Value::variant(Value::str("Login"));
            let properties = Value::dict(
                Type::String,
                Type::Variant,
                vec![(Value::str("org.freedesktop.Secret.Collection.Label"), label)],
            );
            let reply =
                self.call(SERVICE_PATH, SERVICE, "CreateCollection", vec![properties, Value::str("default")])?;
            collection = path_arg(&reply, 0)?;
            let prompt = path_arg(&reply, 1)?;
            if prompt != NONE {
                let refused = SecretStoreError::Unavailable("the Secret Service has no default collection".into());
                let made = self.prompt(&prompt, refused)?;
                collection = made.as_str().unwrap_or(NONE).to_string();
            }
            if collection == NONE {
                return Err(SecretStoreError::Unavailable("the Secret Service made no default collection".into()));
            }
        }
        let locked = self.bus.get_property(SECRETS, &collection, COLLECTION, "Locked", TIMEOUT).map_err(error_of)?;
        if locked.as_bool() == Some(true) {
            self.unlock(std::slice::from_ref(&collection))?;
        }
        Ok(collection)
    }

    /// The items of `service`'s `key`, unlocked (the locked ones unlocked first).
    fn items(&mut self, service: &str, key: &str) -> Result<Vec<String>, SecretStoreError> {
        let reply = self.call(SERVICE_PATH, SERVICE, "SearchItems", vec![attributes(service, key)])?;
        let (mut unlocked, locked) = (paths(reply.arg(0)), paths(reply.arg(1)));
        if !locked.is_empty() {
            self.unlock(&locked)?;
            unlocked.extend(locked);
        }
        Ok(unlocked)
    }
}

impl SecretBackend for SecretService {
    fn default_service(&self) -> String {
        kompoz_platform_sys::system::app_id()
    }

    fn set(&self, service: &str, key: &str, value: &[u8], cancel: &SecretCancel) -> Result<(), SecretStoreError> {
        self.with_session(cancel, |c| {
            let collection = c.default_collection()?;
            let properties = Value::dict(
                Type::String,
                Type::Variant,
                vec![
                    (
                        Value::str("org.freedesktop.Secret.Item.Label"),
                        Value::variant(Value::str(format!("{service}: {key}"))),
                    ),
                    (Value::str("org.freedesktop.Secret.Item.Attributes"), Value::variant(attributes(service, key))),
                ],
            );
            let secret = Value::Struct(vec![
                Value::path(&c.session),
                bytes(&[]),
                bytes(value),
                Value::str("application/octet-stream"),
            ]);
            let reply =
                c.call(&collection, COLLECTION, "CreateItem", vec![properties, secret, Value::Boolean(true)])?;
            let prompt = path_arg(&reply, 1)?;
            if prompt != NONE {
                c.prompt(&prompt, SecretStoreError::Locked)?;
            }
            Ok(())
        })
    }

    fn get(&self, service: &str, key: &str, cancel: &SecretCancel) -> Result<Option<Vec<u8>>, SecretStoreError> {
        self.with_session(cancel, |c| {
            let Some(item) = c.items(service, key)?.into_iter().next() else { return Ok(None) };
            let session = c.session.clone();
            let reply = c.call(&item, ITEM, "GetSecret", vec![Value::path(session)])?;
            // (oayays: the session, its parameters, the value, its content type)
            let value = reply.arg(0).and_then(Value::fields).and_then(|f| f.get(2)).and_then(Value::items);
            let value = value.ok_or_else(|| SecretStoreError::Platform("GetSecret's reply".into()))?;
            Ok(Some(value.iter().filter_map(Value::as_u8).collect()))
        })
    }

    fn delete(&self, service: &str, key: &str, cancel: &SecretCancel) -> Result<bool, SecretStoreError> {
        self.with_session(cancel, |c| {
            let items = c.items(service, key)?;
            for item in &items {
                let reply = c.call(item, ITEM, "Delete", vec![])?;
                let prompt = path_arg(&reply, 0)?;
                if prompt != NONE {
                    c.prompt(&prompt, SecretStoreError::Locked)?;
                }
            }
            Ok(!items.is_empty())
        })
    }
}

/// The session's Secret Service as the app's secret store (set as the platform starts).
pub fn install() {
    crate::set_secret_backend(Some(Arc::new(SecretService::session())));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_services_errors_are_told_apart() {
        let remote = |name: &str| Error::Remote { name: name.into(), message: "m".into() };
        assert!(error_of(remote("org.freedesktop.DBus.Error.ServiceUnknown")).is_unavailable());
        assert!(error_of(remote("org.freedesktop.DBus.Error.AccessDenied")).is_unavailable());
        assert_eq!(error_of(remote("org.freedesktop.Secret.Error.IsLocked")), SecretStoreError::Locked);
        assert!(matches!(error_of(remote("org.freedesktop.Secret.Error.NoSession")), SecretStoreError::Platform(_)));
        assert!(matches!(error_of(Error::Timeout), SecretStoreError::Platform(_)));
    }

    #[test]
    fn a_secret_is_found_by_its_schema_service_and_key() {
        let a = attributes("dev.kompozr.showcase", "token");
        assert_eq!(a.get("xdg:schema").and_then(Value::as_str), Some(SCHEMA));
        assert_eq!(a.get("service").and_then(Value::as_str), Some("dev.kompozr.showcase"));
        assert_eq!(a.get("key").and_then(Value::as_str), Some("token"));
    }
}
