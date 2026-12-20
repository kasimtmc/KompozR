//! What the macOS Notification Center's backend decides without AppKit (tested on every host): the AppleScript that
//! shows a notification where the app has no bundle (stage 20 WP4c: moved here from the core platform).

use crate::{Notification, NotificationType};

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
