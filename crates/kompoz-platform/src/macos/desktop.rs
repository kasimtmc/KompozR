//! What the macOS platform's tray icons and notifications decide without AppKit (tested on every host): what a
//! status item's click does, and the AppleScript that shows a notification where the app has no bundle.

use kompoz_ui::window::{Notification, NotificationType};

/// How a status item's button was pressed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Press {
    /// The left button.
    Primary,
    /// The right button, or the left with Control held (macOS's secondary click).
    Secondary,
    /// Not by the mouse (VoiceOver's press, Full Keyboard Access): as a left click.
    Other,
}

/// What a press on a tray icon does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TrayClick {
    /// Its menu opens.
    Menu,
    /// Its `on_action`.
    Action,
}

/// What `press` does on a tray icon with a menu or without one: Compose Desktop's Tray on macOS opens the menu on a
/// left click and calls `on_action` on a right click; without a menu, `on_action` is the left click's too (it would
/// do nothing else).
pub fn tray_click(press: Press, has_menu: bool) -> TrayClick {
    match press {
        Press::Secondary => TrayClick::Action,
        Press::Primary | Press::Other if has_menu => TrayClick::Menu,
        Press::Primary | Press::Other => TrayClick::Action,
    }
}

/// The AppleScript that shows `n` (`display notification`): its text (its title as the text where it has none, as
/// the command needs one), its title, a sound for a warning (Funk) or an error (Basso), macOS's alert sounds.
pub fn notification_script(n: &Notification) -> String {
    let (text, title) =
        if n.message.is_empty() { (n.title.as_str(), "") } else { (n.message.as_str(), n.title.as_str()) };
    let mut script = format!("display notification \"{}\"", apple_script_text(text));
    if !title.is_empty() {
        script += &format!(" with title \"{}\"", apple_script_text(title));
    }
    match n.r#type {
        NotificationType::Warning => script += " sound name \"Funk\"",
        NotificationType::Error => script += " sound name \"Basso\"",
        NotificationType::None | NotificationType::Info => {}
    }
    script
}

/// `s` inside an AppleScript string's quotes (its backslashes and quotes escaped; line breaks may stay).
fn apple_script_text(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_left_click_opens_the_menu_a_right_click_is_the_action() {
        assert_eq!(tray_click(Press::Primary, true), TrayClick::Menu);
        assert_eq!(tray_click(Press::Secondary, true), TrayClick::Action);
        assert_eq!(tray_click(Press::Other, true), TrayClick::Menu);
        // Without a menu, every press is the action.
        assert_eq!(tray_click(Press::Primary, false), TrayClick::Action);
        assert_eq!(tray_click(Press::Secondary, false), TrayClick::Action);
        assert_eq!(tray_click(Press::Other, false), TrayClick::Action);
    }

    #[test]
    fn a_notification_as_apple_script() {
        let n = Notification::new("AirLink", "3 dosya \"alındı\"\\", NotificationType::Info);
        assert_eq!(
            notification_script(&n),
            "display notification \"3 dosya \\\"alındı\\\"\\\\\" with title \"AirLink\""
        );
        let n = Notification::new("Bitti", "", NotificationType::Error);
        assert_eq!(notification_script(&n), "display notification \"Bitti\" sound name \"Basso\"");
        let n = Notification::new("", "Dikkat", NotificationType::Warning);
        assert_eq!(notification_script(&n), "display notification \"Dikkat\" sound name \"Funk\"");
    }
}
