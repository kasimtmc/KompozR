//! A single instance's launches on Linux: the app's id owned on the session bus (a Flatpak's sandbox lets an app own
//! its id), its object serving `org.freedesktop.Application` (`Activate`, `Open`: the desktop's D-Bus activation, a
//! later launch of an app not of KompozR's) and KompozR's own `dev.kompozr.Application.CommandLine` (the arguments,
//! the directory, the platform's data: the activation token, the startup notification's id). A later launch calls
//! `CommandLine` on the owner and ends. Without a session bus: an abstract Unix socket
//! ([`claim_abstract`](super::unix_socket::claim_abstract)).

use crate::unix_socket::claim_abstract;
use crate::{Claim, deliver};
use kompoz_platform_sys::linux::dbus::{Connection, Message, MessageType, Type, Value, errors};
use kompoz_platform_sys::system::log;
use kompoz_ui::single_instance::SecondInstance;
use std::time::Duration;

/// KompozR's own interface on the app's object.
pub const INTERFACE: &str = "dev.kompozr.Application";
/// The desktop's (the Desktop Entry spec's D-Bus activation).
pub const FREEDESKTOP: &str = "org.freedesktop.Application";
/// How long a later launch waits for the first's answer.
const PATIENCE: Duration = Duration::from_secs(5);

/// The bus name an app's id is owned as: the id itself where it is a valid bus name of two elements or more
/// (`dev.kompozr.showcase`); else made one (`dev.kompozr.App.<id's letters>`), each element's first character not a
/// digit.
pub fn bus_name(app_id: &str) -> String {
    let element = |e: &str| {
        let mut out: String =
            e.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
        if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
            out.insert(0, '_');
        }
        out
    };
    let valid = app_id.len() <= 255
        && app_id.split('.').count() >= 2
        && app_id.split('.').all(|e| {
            !e.is_empty()
                && !e.starts_with(|c: char| c.is_ascii_digit())
                && e.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        });
    if valid {
        return app_id.to_string();
    }
    let mut name = format!("dev.kompozr.App.{}", element(&app_id.replace('.', "_")));
    name.truncate(255);
    name
}

/// The object path of `name` (the spec's: its dots as slashes, its dashes as underscores).
pub fn object_path(name: &str) -> String {
    format!("/{}", name.replace('.', "/").replace('-', "_"))
}

/// The claim: the bus where there is one, else the abstract socket.
pub(crate) fn claim(app_id: &str, launch: &SecondInstance) -> Claim {
    match Connection::session() {
        Ok(bus) => claim_on(bus, &bus_name(app_id), launch),
        Err(_) => claim_abstract(app_id, launch),
    }
}

/// The claim of `name` on `bus` (a test's bus too).
pub fn claim_on(mut bus: Connection, name: &str, launch: &SecondInstance) -> Claim {
    const DO_NOT_QUEUE: u32 = 4;
    match bus.request_name(name, DO_NOT_QUEUE) {
        Ok(1 | 4) => {
            serve(bus, name.to_string());
            Claim::First
        }
        Ok(_) => match hand_over(&mut bus, name, launch) {
            Ok(()) => Claim::HandedOver,
            Err(why) => {
                log(&format!(
                    "kompoz: single instance: {name} runs but didn't take this launch ({why}): running as another"
                ));
                Claim::First
            }
        },
        Err(why) => {
            log(&format!("kompoz: single instance: {name} not claimed ({why}): running as another instance"));
            Claim::First
        }
    }
}

/// The platform's data a call carries: the token, by both its names.
fn platform_data(token: Option<&str>) -> Value {
    let entries = token
        .map(|t| {
            vec![
                (Value::str("activation-token"), Value::variant(Value::str(t))),
                (Value::str("desktop-startup-id"), Value::variant(Value::str(t))),
            ]
        })
        .unwrap_or_default();
    Value::dict(Type::String, Type::Variant, entries)
}

/// The token in a call's platform data.
fn token_of(data: Option<&Value>) -> Option<String> {
    let data = data?;
    ["activation-token", "desktop-startup-id"]
        .iter()
        .find_map(|k| data.get(k).and_then(|v| v.unwrap_variants().as_str()).map(String::from))
        .filter(|t| !t.is_empty())
}

/// This launch to the first: KompozR's `CommandLine`; an owner without it (not a KompozR app) activated, its URIs
/// opened.
fn hand_over(
    bus: &mut Connection,
    name: &str,
    launch: &SecondInstance,
) -> Result<(), kompoz_platform_sys::linux::dbus::Error> {
    let path = object_path(name);
    let args = Value::array(Type::String, launch.args.iter().map(Value::str).collect());
    let data = platform_data(launch.activation_token.as_deref());
    let body = vec![args, Value::str(&launch.cwd), data.clone()];
    match bus.call_method(name, &path, INTERFACE, "CommandLine", body, PATIENCE) {
        Err(e)
            if e.remote_name() == Some(errors::UNKNOWN_METHOD)
                || e.remote_name() == Some(errors::UNKNOWN_INTERFACE) =>
        {
            bus.call_method(name, &path, FREEDESKTOP, "Activate", vec![data], PATIENCE).map(drop)
        }
        other => other.map(drop),
    }
}

/// The program's name, as a launch's first argument where the call has none.
fn program() -> String {
    std::env::args().next().unwrap_or_default()
}

/// A call to the app's object: the launch it is, if it is one.
pub fn launch_of(call: &Message) -> Option<SecondInstance> {
    let strings = |v: Option<&Value>| -> Vec<String> {
        v.and_then(Value::items)
            .map(|i| i.iter().filter_map(|s| s.as_str().map(String::from)).collect())
            .unwrap_or_default()
    };
    match (call.interface.as_deref(), call.member.as_deref()) {
        (Some(INTERFACE), Some("CommandLine")) => Some(SecondInstance {
            args: strings(call.arg(0)),
            cwd: call.arg(1).and_then(Value::as_str).unwrap_or_default().to_string(),
            activation_token: token_of(call.arg(2)),
        }),
        (Some(FREEDESKTOP), Some("Activate")) => {
            Some(SecondInstance { args: vec![program()], cwd: String::new(), activation_token: token_of(call.arg(0)) })
        }
        (Some(FREEDESKTOP), Some("Open")) => {
            let mut args = vec![program()];
            args.extend(strings(call.arg(0)));
            Some(SecondInstance { args, cwd: String::new(), activation_token: token_of(call.arg(1)) })
        }
        _ => None,
    }
}

/// The first's object on the bus, on a thread of its own as long as the bus is there: each launch delivered.
fn serve(mut bus: Connection, name: String) {
    let path = object_path(&name);
    let spawned = std::thread::Builder::new().name("kompoz-instance".into()).spawn(move || {
        loop {
            let call = match bus.read(None, None) {
                Ok(Some(m)) if m.kind == MessageType::MethodCall => m,
                Ok(_) => continue,
                Err(_) => break,
            };
            if bus.answer_peer(&call).unwrap_or(false) {
                continue;
            }
            let answered = if call.path.as_deref() != Some(path.as_str()) {
                bus.reply_error(&call, errors::UNKNOWN_OBJECT, "no such object")
            } else if let Some(launch) = launch_of(&call) {
                deliver(launch);
                bus.reply(&call, Vec::new())
            } else if call.interface.as_deref() == Some(FREEDESKTOP) && call.member.as_deref() == Some("ActivateAction")
            {
                bus.reply(&call, Vec::new()) // (the app has no actions of the desktop's)
            } else if call.interface.as_deref() == Some("org.freedesktop.DBus.Introspectable") {
                bus.reply(&call, vec![Value::str(INTROSPECTION)])
            } else {
                bus.reply_error(&call, errors::UNKNOWN_METHOD, "no such method")
            };
            if answered.is_err() {
                break;
            }
        }
    });
    if spawned.is_err() {
        log("kompoz: single instance: no thread to hear the later launches on");
    }
}

/// The object's interfaces, as `Introspect` gives them.
const INTROSPECTION: &str = r#"<!DOCTYPE node PUBLIC "-//freedesktop//DTD D-BUS Object Introspection 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/introspect.dtd">
<node>
  <interface name="org.freedesktop.Application">
    <method name="Activate"><arg type="a{sv}" name="platform_data" direction="in"/></method>
    <method name="Open"><arg type="as" name="uris" direction="in"/><arg type="a{sv}" name="platform_data" direction="in"/></method>
    <method name="ActivateAction"><arg type="s" name="action_name" direction="in"/><arg type="av" name="parameter" direction="in"/><arg type="a{sv}" name="platform_data" direction="in"/></method>
  </interface>
  <interface name="dev.kompozr.Application">
    <method name="CommandLine"><arg type="as" name="arguments" direction="in"/><arg type="s" name="cwd" direction="in"/><arg type="a{sv}" name="platform_data" direction="in"/></method>
  </interface>
</node>
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_ids_become_bus_names_and_paths() {
        assert_eq!(bus_name("dev.kompozr.showcase"), "dev.kompozr.showcase");
        assert_eq!(bus_name("showcase"), "dev.kompozr.App.showcase");
        assert_eq!(bus_name("my app.2"), "dev.kompozr.App.my_app_2");
        assert_eq!(bus_name("2fa"), "dev.kompozr.App._2fa");
        assert_eq!(object_path("dev.kompozr.my-app"), "/dev/kompozr/my_app");
    }

    /// The calls a later launch and the desktop make, read as launches; others not.
    #[test]
    fn calls_read_as_launches() {
        let path = object_path("dev.kompozr.showcase");
        let call =
            Message::method_call(Some("dev.kompozr.showcase"), &path, Some(INTERFACE), "CommandLine").with_body(vec![
                Value::array(Type::String, vec![Value::str("app"), Value::str("a.txt")]),
                Value::str("/home"),
                platform_data(Some("tok")),
            ]);
        assert_eq!(
            launch_of(&call),
            Some(SecondInstance {
                args: vec!["app".into(), "a.txt".into()],
                cwd: "/home".into(),
                activation_token: Some("tok".into())
            })
        );
        let open = Message::method_call(None, &path, Some(FREEDESKTOP), "Open")
            .with_body(vec![Value::array(Type::String, vec![Value::str("file:///x")]), platform_data(None)]);
        let launch = launch_of(&open).expect("a launch");
        assert_eq!(launch.args[1..], ["file:///x".to_string()]);
        assert_eq!(launch.activation_token, None);
        let other = Message::method_call(None, &path, Some(FREEDESKTOP), "ActivateAction");
        assert_eq!(launch_of(&other), None);
    }
}
