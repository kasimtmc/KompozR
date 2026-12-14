//! (stage 19) A toast's XML and its activation's arguments (what windows/toasts.rs shows the app's notifications with):
//! plain Rust, tested on every host.
//!
//! The title, the text and the progress are bound (`{title}`, `{message}`, `{progressValue}`…), so that an update
//! changes them through the toast's `NotificationData` without showing it again; what isn't bound (the buttons,
//! whether there is a bar, whether it is silent) is the toast's [`ToastShape`]: a change of it shows the toast anew, in
//! place of the old one.

use kompoz_ui::notifications::FOREGROUND_JOB_CANCEL_ACTION;
use kompoz_ui::window::Notification;

/// The group every toast of the app's is in (their tags are the app's ids).
pub const GROUP: &str = "kompoz";

/// What a toast's XML is made of.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ToastShape {
    /// The buttons: their ids and texts.
    pub actions: Vec<(String, String)>,
    pub progress: bool,
    /// No sound (an update, a running job, a quiet channel).
    pub silent: bool,
    /// Kept on screen until it is answered (a running job: Windows' "reminder" scenario).
    pub ongoing: bool,
}

impl ToastShape {
    /// Notification `n`'s; `silent` where its channel is quiet.
    pub fn of(n: &Notification, silent: bool) -> ToastShape {
        let actions = n
            .actions
            .iter()
            .map(|a| {
                let title =
                    if a.title.is_empty() && a.id == FOREGROUND_JOB_CANCEL_ACTION { "Cancel" } else { &a.title };
                (a.id.clone(), title.to_string())
            })
            .collect();
        ToastShape { actions, progress: n.progress.is_some(), silent: silent || n.ongoing, ongoing: n.ongoing }
    }
}

fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && !matches!(c, '\n' | '\t') => {}
            c => out.push(c),
        }
    }
    out
}

/// The arguments a toast's activation carries: `kompoz:<id>:<action>` (the action empty: the toast itself).
pub fn arguments(id: i32, action: &str) -> String {
    format!("kompoz:{id}:{action}")
}

/// The app's id and the action an activation's arguments name.
pub fn parse_arguments(arguments: &str) -> Option<(i32, String)> {
    let (id, action) = arguments.strip_prefix("kompoz:")?.split_once(':')?;
    Some((id.parse().ok()?, action.to_string()))
}

/// Notification `id`'s toast, of `shape`.
pub fn toast_xml(id: i32, shape: &ToastShape) -> String {
    let scenario = if shape.ongoing { " scenario=\"reminder\"" } else { "" };
    let mut xml = format!(
        "<toast launch=\"{}\" activationType=\"foreground\"{scenario}><visual><binding template=\"ToastGeneric\">\
         <text>{{title}}</text>",
        escaped(&arguments(id, ""))
    );
    if shape.progress {
        xml.push_str(
            "<progress value=\"{progressValue}\" valueStringOverride=\"{progressValueString}\" \
             status=\"{message}\"/>",
        );
    } else {
        xml.push_str("<text>{message}</text>");
    }
    xml.push_str("</binding></visual>");
    if !shape.actions.is_empty() {
        xml.push_str("<actions>");
        for (action, title) in shape.actions.iter().take(5) {
            xml.push_str(&format!(
                "<action content=\"{}\" arguments=\"{}\" activationType=\"foreground\"/>",
                escaped(title),
                escaped(&arguments(id, action))
            ));
        }
        xml.push_str("</actions>");
    }
    if shape.silent {
        xml.push_str("<audio silent=\"true\"/>");
    }
    xml.push_str("</toast>");
    xml
}

/// The values bound in a toast of notification `n`: its title, its text and its progress (`progressValue` 0 to 1 or
/// `indeterminate`, `progressValueString` the percent).
pub fn bound_values(n: &Notification) -> Vec<(&'static str, String)> {
    let mut values = vec![("title", n.title.clone()), ("message", n.message.clone())];
    if let Some(p) = n.progress {
        let value = p.fraction().map_or_else(|| "indeterminate".to_string(), |f| format!("{f:.3}"));
        values.push(("progressValue", value));
        values.push(("progressValueString", p.percent().map_or(String::new(), |v| format!("{v}%"))));
    }
    values
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_ui::notifications::{NotificationAction, NotificationProgress};
    use kompoz_ui::window::NotificationType;

    #[test]
    fn a_toast_binds_what_changes() {
        let mut n = Notification::new("Kopya", "a & b", NotificationType::None);
        n.actions = vec![
            NotificationAction { id: "open".into(), title: "Aç <hemen>".into() },
            NotificationAction { id: FOREGROUND_JOB_CANCEL_ACTION.into(), title: String::new() },
        ];
        let shape = ToastShape::of(&n, false);
        assert_eq!(
            toast_xml(4, &shape),
            "<toast launch=\"kompoz:4:\" activationType=\"foreground\"><visual><binding template=\"ToastGeneric\">\
             <text>{title}</text><text>{message}</text></binding></visual><actions>\
             <action content=\"Aç &lt;hemen&gt;\" arguments=\"kompoz:4:open\" activationType=\"foreground\"/>\
             <action content=\"Cancel\" arguments=\"kompoz:4:dev.kompozr.cancel\" activationType=\"foreground\"/>\
             </actions></toast>"
        );
        n.progress = Some(NotificationProgress { progress: 1, max: 3, indeterminate: false });
        n.ongoing = true;
        let shape = ToastShape::of(&n, false);
        let xml = toast_xml(4, &shape);
        assert!(xml.contains("scenario=\"reminder\"") && xml.contains("status=\"{message}\""), "{xml}");
        assert!(xml.ends_with("<audio silent=\"true\"/></toast>"), "{xml}");
        let values = bound_values(&n);
        assert_eq!(values[2], ("progressValue", "0.333".to_string()));
        assert_eq!(values[3], ("progressValueString", "33%".to_string()));
        assert_eq!(parse_arguments("kompoz:4:dev.kompozr.cancel"), Some((4, FOREGROUND_JOB_CANCEL_ACTION.into())));
        assert_eq!(parse_arguments("kompoz:-2:"), Some((-2, String::new())));
        assert_eq!(parse_arguments("other"), None);
    }
}
