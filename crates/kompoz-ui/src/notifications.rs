//! (stage 19) What a [`Notification`](crate::window::Notification) carries besides Compose Desktop's title, text
//! and type: its buttons ([`NotificationAction`]), its progress bar ([`NotificationProgress`]) and its channel
//! ([`DEFAULT_CHANNEL_ID`] where it names none). (stage 20) Plain data, kept with the tray's `Notification`; showing
//! the app's own notifications, their channels, actions and long jobs is the KompozR library kompoz-notifications'.

use kompoz_runtime::{KotlinProperties, named};

/// The channel of a notification that names none (on Android: the app's name, the default importance).
pub const DEFAULT_CHANNEL_ID: &str = "dev.kompozr.default";

/// A button of a notification (Android's `NotificationCompat.Action`): its id, told back as the user presses it
/// ([`NotificationActionEvent::action_id`]), and its text.
#[derive(Clone, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct NotificationAction {
    pub id: String,
    pub title: String,
}

/// `NotificationAction(id, title)`.
#[named(type)]
pub fn NotificationAction(id: impl Into<String>, title: impl Into<String>) -> NotificationAction {
    NotificationAction { id: id.into(), title: title.into() }
}

/// A notification's progress bar (Android's `setProgress(max, progress, indeterminate)`): `progress` of `max`, or
/// running without an end known.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct NotificationProgress {
    pub progress: i32,
    pub max: i32,
    pub indeterminate: bool,
}

/// `NotificationProgress(progress, max = 100, indeterminate = false)`.
#[named(type)]
pub fn NotificationProgress(
    progress: i32,
    #[default(100)] max: i32,
    #[default(false)] indeterminate: bool,
) -> NotificationProgress {
    NotificationProgress { progress, max, indeterminate }
}

impl NotificationProgress {
    /// How far it is, 0 to 1 (none: indeterminate, or no `max`).
    pub fn fraction(&self) -> Option<f32> {
        (!self.indeterminate && self.max > 0).then(|| (self.progress as f32 / self.max as f32).clamp(0.0, 1.0))
    }

    /// How far it is in percent, 0 to 100 (none: indeterminate).
    pub fn percent(&self) -> Option<i32> {
        self.fraction().map(|f| (f * 100.0).floor() as i32)
    }

    /// What a platform without a progress bar writes of it under the text: `40%`, or `…` while indeterminate.
    pub fn text(&self) -> String {
        self.percent().map_or_else(|| "…".to_string(), |p| format!("{p}%"))
    }
}
