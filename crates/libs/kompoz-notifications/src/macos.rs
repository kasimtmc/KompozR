//! (stage 19) The app's own notifications on macOS: UNUserNotificationCenter's, from an app run from its bundle
//! (osascript's `display notification` from a bare program: no buttons, no update, no click back). The center has
//! one delegate for the process, which kompoz-tray's tray icons' notifications use too ([`macos_center`](crate::macos_center),
//! stage 20 WP4c: the core platform's before), and this backend shows the app's notifications through it, its
//! buttons and clicks told back here.

use crate::macos_center as center;
use crate::{
    Notification, NotificationActionEvent, NotificationPermissionAnswer, PlatformNotifications,
    deliver_notification_action,
};
use std::sync::{Arc, OnceLock};

/// The app's notifications on macOS.
struct MacNotifications;

/// The process's: the center's answers told to the app from now on.
pub(crate) fn notifications() -> Option<Arc<dyn PlatformNotifications>> {
    static ONE: OnceLock<Arc<MacNotifications>> = OnceLock::new();
    let one = ONE.get_or_init(|| {
        center::set_app_action_handler(Some(action));
        Arc::new(MacNotifications)
    });
    Some(one.clone())
}

/// A button pressed, or one of the app's notifications clicked (`action` empty), from the center's thread.
fn action(id: i32, action: String) {
    deliver_notification_action(NotificationActionEvent { notification_id: id, action_id: action });
}

impl PlatformNotifications for MacNotifications {
    fn notify(&self, id: i32, notification: &Notification) {
        center::notify_app(id, notification);
    }

    fn cancel(&self, id: i32) {
        center::cancel_app(id);
    }

    /// Whether the user allowed them, as the center last said (from a bare program: osascript's, always).
    fn are_notifications_enabled(&self) -> bool {
        center::app_notifications_enabled()
    }

    /// The center's question (asked once; later its answer at once).
    fn request_permission(&self, answer: NotificationPermissionAnswer) {
        center::request_app_permission(Box::new(move |allowed| answer.give(allowed)));
    }
}
