//! (stage 19) The app's own notifications on the web (kompoz-ui's `PlatformNotifications`): the Notification API's,
//! where the user allowed them (`request_permission` asks; the browser asks only after a touch or a click of the
//! user's). Each is tagged by the app's id, so that one shown again replaces the one there (silently: an update, a
//! running job). A click on it focuses the page and is told to the app (`deliver_notification_action`, its action
//! empty).
//!
//! What the web lacks: no buttons (a page's notifications have none: only a service worker's do — the app's buttons
//! are left out, a click on the notification is all that comes back), no progress bar (the progress is written in its
//! text), no channels (a quiet channel's are silent), and none at all on Chrome for Android, which shows only a service
//! worker's (the API throws there: said once in the console). A long job runs on the page's thread (see kompoz-ui's
//! `start_foreground_job`).

use super::sys;
use kompoz_ui::notifications::{
    DEFAULT_CHANNEL_ID, NotificationChannel, NotificationImportance, NotificationPermissionAnswer,
    PlatformNotifications,
};
use kompoz_ui::window::Notification;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

struct WebNotifications {
    /// The ids shown (an update: silent).
    shown: Mutex<BTreeSet<i32>>,
    /// The quiet channels (Min, Low).
    quiet: Mutex<BTreeSet<String>>,
}

/// The permission's answers waited for, by request.
static ASKED: Mutex<Vec<(u32, NotificationPermissionAnswer)>> = Mutex::new(Vec::new());

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The page's.
pub(super) fn notifications() -> Option<Arc<dyn PlatformNotifications>> {
    static ONE: OnceLock<Arc<WebNotifications>> = OnceLock::new();
    let one = ONE.get_or_init(|| {
        Arc::new(WebNotifications { shown: Mutex::new(BTreeSet::new()), quiet: Mutex::new(BTreeSet::new()) })
    });
    Some(one.clone())
}

/// Request `request` answered (a `notifypermission` record).
pub(super) fn answered(request: u32, granted: bool) {
    let answer = {
        let mut asked = lock(&ASKED);
        asked.iter().position(|(r, _)| *r == request).map(|at| asked.remove(at).1)
    };
    if let Some(answer) = answer {
        answer.give(granted);
    }
}

impl PlatformNotifications for WebNotifications {
    fn notify(&self, id: i32, n: &Notification) {
        let update = !lock(&self.shown).insert(id);
        let channel = if n.channel_id.is_empty() { DEFAULT_CHANNEL_ID } else { n.channel_id.as_str() };
        let quiet = lock(&self.quiet).contains(channel);
        sys::notify(id, &n.title, &n.message_with_progress(), update || n.ongoing || quiet);
    }

    fn cancel(&self, id: i32) {
        lock(&self.shown).remove(&id);
        sys::notify_close(id);
    }

    fn create_channel(&self, channel: &NotificationChannel) {
        let mut quiet = lock(&self.quiet);
        quiet.remove(&channel.id);
        if matches!(channel.importance, NotificationImportance::Min | NotificationImportance::Low) {
            quiet.insert(channel.id.clone());
        }
    }

    fn are_notifications_enabled(&self) -> bool {
        sys::notify_permission() == 1
    }

    fn request_permission(&self, answer: NotificationPermissionAnswer) {
        match sys::notify_permission() {
            1 => answer.give(true),
            2 | 3 => answer.give(false),
            _ => {
                static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
                let request = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                lock(&ASKED).push((request, answer));
                sys::notify_request(request);
            }
        }
    }
}
