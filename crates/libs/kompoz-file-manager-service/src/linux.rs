//! (stage 21) The file manager service on Linux: `org.freedesktop.FileManager1` owned on a bus (the session's, or a
//! test's), its object served on a thread of its own — `ShowFolders`, `ShowItems`, `ShowItemProperties` (each `as
//! uris, s startup_id`) answered at once and handed to the app, `Introspect` and `Ping` answered —, the name
//! given back as the service is dropped (an eventfd wakes the thread). `NameLost` (another file manager took the
//! name: it may, `ALLOW_REPLACEMENT`) ends it.

use crate::{
    FILE_MANAGER_INTERFACE, FILE_MANAGER_NAME, FILE_MANAGER_PATH, FileManagerRequest, FileManagerRequestHandler,
    FileManagerRequestKind, FileManagerServiceBackend, FileManagerServiceError, ServedFileManager,
};
use kompoz_platform_sys::linux::dbus::{Connection, MatchRule, Message, MessageType, Value, errors};
use kompoz_platform_sys::unix::sys::{eventfd, eventfd_write};
use std::os::fd::{AsFd, OwnedFd};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

/// `RequestName`'s flags and answers.
const ALLOW_REPLACEMENT: u32 = 1;
const REPLACE_EXISTING: u32 = 2;
const DO_NOT_QUEUE: u32 = 4;
const PRIMARY_OWNER: u32 = 1;
const ALREADY_OWNER: u32 = 4;
const BUS: &str = "org.freedesktop.DBus";

/// The service's thread, what wakes it, and whether it still owns the name.
struct Served {
    wake: Arc<OwnedFd>,
    serving: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Served {
    fn drop(&mut self) {
        self.serving.store(false, Ordering::SeqCst);
        let _ = eventfd_write(self.wake.as_fd(), 1);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// A call to the object: the request it is, if it is one.
pub fn request_of(call: &Message) -> Option<FileManagerRequest> {
    if call.interface.as_deref().is_some_and(|i| i != FILE_MANAGER_INTERFACE) {
        return None;
    }
    let kind = match call.member.as_deref()? {
        "ShowFolders" => FileManagerRequestKind::ShowFolders,
        "ShowItems" => FileManagerRequestKind::ShowItems,
        "ShowItemProperties" => FileManagerRequestKind::ShowItemProperties,
        _ => return None,
    };
    if call.signature() != "ass" {
        return None;
    }
    let uris = call.arg(0)?.items()?.iter().filter_map(|u| u.as_str().map(String::from)).collect();
    let token = call.arg(1).and_then(Value::as_str).filter(|t| !t.is_empty()).map(String::from);
    Some(FileManagerRequest { kind, uris, activation_token: token })
}

/// Linux's file manager service: on the session bus, or a test's.
#[derive(Clone, Debug)]
pub struct SessionBus {
    /// The bus's address (none: the session's, as it is when the service is served).
    address: Option<String>,
}

impl SessionBus {
    /// The session's.
    pub fn session() -> SessionBus {
        SessionBus { address: None }
    }

    /// A test's: the bus at `address`.
    pub fn at(address: &str) -> SessionBus {
        SessionBus { address: Some(address.to_string()) }
    }
}

impl FileManagerServiceBackend for SessionBus {
    fn is_available(&self) -> bool {
        self.address.is_some() || kompoz_platform_sys::linux::dbus::session_bus_address().is_some()
    }

    fn serve(
        &self,
        replace_existing: bool,
        on_request: FileManagerRequestHandler,
    ) -> Result<Box<dyn ServedFileManager>, FileManagerServiceError> {
        let address = self
            .address
            .clone()
            .or_else(kompoz_platform_sys::linux::dbus::session_bus_address)
            .ok_or(FileManagerServiceError::Unsupported)?;
        serve(&address, replace_existing, on_request).map(|s| Box::new(s) as Box<dyn ServedFileManager>)
    }
}

impl ServedFileManager for Served {
    fn is_serving(&self) -> bool {
        self.serving.load(Ordering::SeqCst)
    }
}

fn serve(
    address: &str,
    replace_existing: bool,
    on_request: FileManagerRequestHandler,
) -> Result<Served, FileManagerServiceError> {
    let failed = |e: kompoz_platform_sys::linux::dbus::Error| FileManagerServiceError::Failed(e.to_string());
    let mut bus = Connection::open(address).map_err(failed)?;
    let rule = MatchRule::signal().sender(BUS).interface(BUS).member("NameLost").arg(0, FILE_MANAGER_NAME);
    bus.add_match(&rule).map_err(failed)?;
    let flags = DO_NOT_QUEUE | ALLOW_REPLACEMENT | if replace_existing { REPLACE_EXISTING } else { 0 };
    match bus.request_name(FILE_MANAGER_NAME, flags).map_err(failed)? {
        PRIMARY_OWNER | ALREADY_OWNER => {}
        _ => return Err(FileManagerServiceError::NameTaken),
    }
    let wake = Arc::new(eventfd().map_err(|e| FileManagerServiceError::Failed(e.to_string()))?);
    let serving = Arc::new(AtomicBool::new(true));
    let (w, s) = (wake.clone(), serving.clone());
    let thread = std::thread::Builder::new()
        .name("kompoz-file-manager".into())
        .spawn(move || run(bus, &w, &s, on_request))
        .map_err(|e| FileManagerServiceError::Failed(format!("no thread to serve on: {e}")))?;
    Ok(Served { wake, serving, thread: Some(thread) })
}

/// The object served until woken (the service dropped), the name lost, or the bus gone.
fn run(mut bus: Connection, wake: &OwnedFd, serving: &AtomicBool, on_request: FileManagerRequestHandler) {
    while serving.load(Ordering::SeqCst) {
        let m = match bus.read(None, Some(wake.as_fd())) {
            Ok(Some(m)) => m,
            Ok(None) => continue,
            Err(_) => break,
        };
        if m.is_signal(BUS, "NameLost") && m.arg(0).and_then(Value::as_str) == Some(FILE_MANAGER_NAME) {
            break;
        }
        if m.kind != MessageType::MethodCall || bus.answer_peer(&m).unwrap_or(false) {
            continue;
        }
        let answered = if m.path.as_deref() != Some(FILE_MANAGER_PATH) {
            bus.reply_error(&m, errors::UNKNOWN_OBJECT, "no such object")
        } else if let Some(request) = request_of(&m) {
            let answered = bus.reply(&m, Vec::new());
            on_request(request);
            answered
        } else if m.interface.as_deref() == Some("org.freedesktop.DBus.Introspectable") {
            bus.reply(&m, vec![Value::str(INTROSPECTION)])
        } else if m.interface.as_deref().is_none_or(|i| i == FILE_MANAGER_INTERFACE) {
            bus.reply_error(&m, errors::INVALID_ARGS, "FileManager1's methods take (as uris, s startup_id)")
        } else {
            bus.reply_error(&m, errors::UNKNOWN_METHOD, "no such method")
        };
        if answered.is_err() {
            break;
        }
    }
    serving.store(false, Ordering::SeqCst);
    // (the name given back; the connection closed with the thread's end gives it back anyway)
    let release = Message::method_call(Some(BUS), "/org/freedesktop/DBus", Some(BUS), "ReleaseName")
        .with_body(vec![Value::str(FILE_MANAGER_NAME)]);
    let _ = bus.call(release, std::time::Duration::from_secs(2));
}

/// The object's interface, as `Introspect` gives it (the freedesktop specification's).
const INTROSPECTION: &str = r#"<!DOCTYPE node PUBLIC "-//freedesktop//DTD D-BUS Object Introspection 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/introspect.dtd">
<node>
  <interface name="org.freedesktop.FileManager1">
    <method name="ShowFolders"><arg type="as" name="URIs" direction="in"/><arg type="s" name="StartupId" direction="in"/></method>
    <method name="ShowItems"><arg type="as" name="URIs" direction="in"/><arg type="s" name="StartupId" direction="in"/></method>
    <method name="ShowItemProperties"><arg type="as" name="URIs" direction="in"/><arg type="s" name="StartupId" direction="in"/></method>
  </interface>
</node>
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_platform_sys::linux::dbus::Type;

    #[test]
    fn calls_read_as_requests() {
        let call = |member: &str, body: Vec<Value>| {
            Message::method_call(Some(FILE_MANAGER_NAME), FILE_MANAGER_PATH, Some(FILE_MANAGER_INTERFACE), member)
                .with_body(body)
        };
        let uris = Value::array(Type::String, vec![Value::str("file:///a"), Value::str("file:///b")]);
        let show = request_of(&call("ShowItems", vec![uris.clone(), Value::str("kwin-1_TIME2")])).unwrap();
        assert_eq!(show.kind, FileManagerRequestKind::ShowItems);
        assert_eq!(show.uris, ["file:///a", "file:///b"]);
        assert_eq!(show.activation_token.as_deref(), Some("kwin-1_TIME2"));
        let folders = request_of(&call("ShowFolders", vec![uris.clone(), Value::str("")])).unwrap();
        assert_eq!((folders.kind, folders.activation_token), (FileManagerRequestKind::ShowFolders, None));
        assert_eq!(
            request_of(&call("ShowItemProperties", vec![uris.clone(), Value::str("")])).map(|r| r.kind),
            Some(FileManagerRequestKind::ShowItemProperties)
        );
        assert_eq!(request_of(&call("ShowItems", vec![uris.clone()])), None, "no startup id");
        assert_eq!(request_of(&call("Other", vec![uris, Value::str("")])), None);
    }
}
