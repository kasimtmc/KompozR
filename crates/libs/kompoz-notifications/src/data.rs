//! What a notification carries (stage 20 WP4c: moved here from kompoz-ui with the tray): Compose Desktop's
//! [`Notification`] (its title, its text, its [`NotificationType`]), and what Android's has besides: its buttons
//! ([`NotificationAction`]), its progress bar ([`NotificationProgress`]) and its channel ([`DEFAULT_CHANNEL_ID`]
//! where it names none). Plain data: the app's own notifications ([`NotificationManager`](crate::NotificationManager))
//! and a tray icon's (the KompozR library kompoz-tray's `TrayState.sendNotification`) both carry it.

use kompoz_graphics::ImageBitmap;
use kompoz_runtime::{KotlinProperties, kompozable, named, remember};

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

/// What kind of notification it is (Compose Desktop's `Notification.Type`): the icon and sound the platform gives
/// it.
///
/// Kotlin: `Notification.Type`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum NotificationType {
    /// A simple one (on Linux the tray icon's own icon).
    #[default]
    None,
    Info,
    Warning,
    Error,
}

/// A notification of the desktop's (Compose Desktop's Notification): its title, its text, its kind; and (stage 19)
/// what Android's has besides, for [`NotificationManager`](crate::NotificationManager): its buttons,
/// its progress bar, its channel, whether the user can swipe it away. A tray icon's state sends its title, text and
/// type alone.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Notification {
    pub title: String,
    pub message: String,
    pub r#type: NotificationType,
    /// Its buttons (Android shows three at most, Windows five, the web none).
    pub actions: Vec<NotificationAction>,
    /// Its progress bar (where the platform draws none, the text says it).
    pub progress: Option<NotificationProgress>,
    /// The channel it goes in (Android's; empty: the app's default, [`DEFAULT_CHANNEL_ID`]).
    pub channel_id: String,
    /// The user can't swipe it away (Android's `setOngoing`; the desktops keep it until it is cancelled).
    pub ongoing: bool,
    /// (stage 20) Its own picture beside its text (Android's `setLargeIcon`: a contact's photo, an album's cover);
    /// none: the app's icon alone, as each platform shows it. Linux: the `image-data` hint (the portal's `icon`);
    /// Windows: the toast's `appLogoOverride`; macOS: an attachment (from the app's bundle); the web: the
    /// Notification API's `icon`.
    pub large_icon: Option<ImageBitmap>,
}

impl Notification {
    pub fn new(title: impl Into<String>, message: impl Into<String>, r#type: NotificationType) -> Notification {
        Notification {
            title: title.into(),
            message: message.into(),
            r#type,
            actions: Vec::new(),
            progress: None,
            channel_id: String::new(),
            ongoing: false,
            large_icon: None,
        }
    }

    /// Its text where the platform draws no progress bar: the progress written under it (`40%`).
    pub fn message_with_progress(&self) -> String {
        match &self.progress {
            Some(p) if self.message.is_empty() => p.text(),
            Some(p) => format!("{}\n{}", self.message, p.text()),
            None => self.message.clone(),
        }
    }

    /// A copy with what is given instead (Compose's `copy`).
    pub fn copy(
        &self,
        title: Option<String>,
        message: Option<String>,
        r#type: Option<NotificationType>,
    ) -> Notification {
        Notification {
            title: title.unwrap_or_else(|| self.title.clone()),
            message: message.unwrap_or_else(|| self.message.clone()),
            r#type: r#type.unwrap_or(self.r#type),
            ..self.clone()
        }
    }
}

/// Compose Desktop's `Notification(title, message, type = Notification.Type.None)`, with Android's (stage 19):
/// `actions = listOf()`, `progress = null`, `channelId = ""`, `ongoing = false`; (stage 20) `largeIcon = null`.
#[named(type)]
pub fn Notification(
    title: impl Into<String>,
    message: impl Into<String>,
    #[default(NotificationType::None)] r#type: NotificationType,
    #[default(Vec::new())] actions: Vec<NotificationAction>,
    #[default(None)] progress: Option<NotificationProgress>,
    #[default(String::new())] channel_id: String,
    #[default(false)] ongoing: bool,
    #[default(None)] large_icon: Option<ImageBitmap>,
) -> Notification {
    Notification { actions, progress, channel_id, ongoing, large_icon, ..Notification::new(title, message, r#type) }
}

/// A notification made once where it is called (Compose Desktop's `rememberNotification`).
#[kompozable]
pub fn remember_notification(
    title: String,
    message: String,
    #[default(NotificationType::None)] r#type: NotificationType,
) -> Notification {
    remember(move || Notification::new(title, message, r#type))
}
