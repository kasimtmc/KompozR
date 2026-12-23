//! (stage 19) The app's own notifications on the web (the library's `PlatformNotifications`): the Notification API's,
//! where the user allowed them (`request_permission` asks; the browser asks only after a touch or a click of the
//! user's). Each is tagged by the app's id, so that one shown again replaces the one there: a first showing is told to
//! the user (its sound, its banner; a quiet channel's not), an update replaces it silently (`renotify: false`), its
//! progress in its text. The page shows an id's at most once a second, the last state always (notifications.js's
//! `WebNotifications`, this library's part of the page's glue). A click on it focuses the page and is told to the app (`deliver_notification_action`, its
//! action empty).
//!
//! (stage 20) Its `icon`: the notification's own picture (`large_icon`, a PNG `data:` URL), else the page's icon
//! (its `<link rel="icon">`: the app's on the web).
//!
//! What the web lacks: no buttons (a page's notifications have none: only a service worker's do — the app's buttons
//! are left out, a click on the notification is all that comes back), no progress bar (the progress is written in its
//! text), no channels (a quiet channel's are silent), and none at all on Chrome for Android, which shows only a service
//! worker's (the API throws there: said once in the console). A long job of `start_foreground_job` runs on the page's
//! thread: its work runs to its end in one turn of the page's (its sleeps don't wait), so its notification is shown
//! once, loud, with where the work ended; one of `launch_foreground_job` is a coroutine, its progress shown over time
//! (a hidden page's coroutines go on: see run.rs). Either's last state is left shown a few seconds before it is
//! closed.

mod sys;

use crate::{
    DEFAULT_CHANNEL_ID, Notification, NotificationActionEvent, NotificationChannel, NotificationImportance,
    NotificationPermissionAnswer, PlatformNotifications,
};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

struct WebNotifications {
    /// The ids shown (an update: silent; a first showing, an ongoing one's too, told to the user).
    shown: Mutex<BTreeSet<i32>>,
    /// The quiet channels (Min, Low).
    quiet: Mutex<BTreeSet<String>>,
}

/// The permission's answers waited for, by request.
static ASKED: Mutex<Vec<(u32, NotificationPermissionAnswer)>> = Mutex::new(Vec::new());

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The page's; the page's records of them heard from now on (`notification`: one clicked; `notifypermission`: the
/// permission's answer).
pub(crate) fn notifications() -> Option<Arc<dyn PlatformNotifications>> {
    static ONE: OnceLock<Arc<WebNotifications>> = OnceLock::new();
    let one = ONE.get_or_init(|| {
        kompoz_platform::backend::web::on_record("notification", clicked);
        kompoz_platform::backend::web::on_record("notifypermission", permission_record);
        Arc::new(WebNotifications { shown: Mutex::new(BTreeSet::new()), quiet: Mutex::new(BTreeSet::new()) })
    });
    Some(one.clone())
}

/// The app's notification clicked (a `notification` record: its id): told to the app (its action empty).
fn clicked(fields: &[String]) {
    if let Some(id) = fields.first().and_then(|f| f.parse::<i32>().ok()) {
        crate::deliver_notification_action(NotificationActionEvent { notification_id: id, action_id: String::new() });
    }
}

/// A `notifypermission` record: the request, whether the user allowed them.
fn permission_record(fields: &[String]) {
    if let [request, granted, ..] = fields
        && let (Ok(request), Ok(granted)) = (request.parse::<u32>(), granted.parse::<i32>())
    {
        answered(request, granted != 0);
    }
}

/// Request `request` answered (a `notifypermission` record).
fn answered(request: u32, granted: bool) {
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
        let icon = n.large_icon.as_ref().and_then(crate::icon::Pixels::of_bitmap).map(|p| p.data_url());
        sys::notify(id, &n.title, &n.message_with_progress(), update || quiet, icon.as_deref().unwrap_or_default());
    }

    fn cancel(&self, id: i32) {
        lock(&self.shown).remove(&id);
        sys::notify_close(id);
    }

    /// (Its last state, which kompoz-ui showed as the job ended, left shown a moment: a job of the page's thread's
    /// begins and ends in one turn.)
    fn stop_foreground(&self, id: i32) {
        lock(&self.shown).remove(&id);
        sys::notify_end(id);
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
