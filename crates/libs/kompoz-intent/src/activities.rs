//! Another app's activity started by an intent ([`start_activity`], Android's `Context.startActivity`) and an intent
//! resolved without starting it ([`resolve_activity`], [`query_intent_activities`]: `PackageManager`'s), over the
//! platform's [`PlatformActivities`].

use crate::intent::{ComponentName, Intent, IntentData};
use kompoz_runtime::KotlinProperties;
use kompoz_ui::configuration::Context;
use std::fmt;
use std::sync::{Arc, RwLock};

/// What [`start_activity`] did.
///
/// Kotlin: `StartActivityResult`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum StartActivityResult {
    /// The activity was started (an app that was running brought to the front as its flags say).
    Started,
    /// No activity takes the intent: no app installed handles it, or the explicit component isn't there (Android's
    /// `ActivityNotFoundException`).
    NoActivity,
    /// This platform starts no other app's activity ([`is_start_activity_available`] is false): the desktops and the
    /// web.
    Unsupported,
    /// The system refused it, in its words (a `SecurityException`: an activity not exported, a permission the app
    /// hasn't).
    Failed(String),
}

impl fmt::Display for StartActivityResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StartActivityResult::Started => f.write_str("started"),
            StartActivityResult::NoActivity => {
                f.write_str("no activity takes the intent (no app handles it, or none visible to this app)")
            }
            StartActivityResult::Unsupported => f.write_str("not possible on this platform"),
            StartActivityResult::Failed(why) => f.write_str(why),
        }
    }
}

/// What starting an intent would do ([`resolve_activity`]), without starting it.
///
/// Kotlin: `IntentResolution`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum IntentResolution {
    /// The one activity it would start: the only one that takes it, the default the user chose among several, or
    /// the explicit component (its app: [`ComponentName::package_name`]).
    Package(ComponentName),
    /// Several apps take it and none is the default: the system would ask the user which (its chooser).
    Chooser,
    /// Nothing would start: no app the app may see takes it (or this platform has none).
    None,
}

/// An activity that takes an intent ([`query_intent_activities`]).
#[derive(Clone, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct ResolvedActivity {
    /// The activity: its app's package and its class.
    pub component: ComponentName,
    /// Its name as the user knows it (its label, in the user's language where the app has it).
    pub label: String,
    /// Whether it is the one the intent starts without asking (the default the user chose, or the only one).
    pub is_default: bool,
}

/// A platform's activities ([`set_activities_backend`]): called on the thread [`start_activity`] and the others are
/// called on (the UI thread, from a click or an effect), answering at once.
pub trait PlatformActivities: Send + Sync {
    /// Starts the activity `intent` resolves to (its flags have `FLAG_ACTIVITY_NEW_TASK`).
    fn start_activity(&self, intent: &IntentData) -> StartActivityResult;

    /// What starting `intent` would do.
    fn resolve_activity(&self, intent: &IntentData) -> IntentResolution;

    /// The activities that take `intent` (those that would start without the user's choice, or that a chooser
    /// would offer), the default first.
    fn query_intent_activities(&self, intent: &IntentData) -> Vec<ResolvedActivity>;
}

static BACKEND: RwLock<Option<Arc<dyn PlatformActivities>>> = RwLock::new(None);

/// Sets the platform's activities (as it starts: Android's as the app's library loads; a test's).
pub fn set_activities_backend(backend: Option<Arc<dyn PlatformActivities>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The platform's activities, if it has them.
pub fn activities_backend() -> Option<Arc<dyn PlatformActivities>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// (stage 21) Whether this platform starts and resolves other apps' activities: Android's; not the desktops and the
/// web, which have no apps by intent (an app shows or hides what starts one by it).
///
/// Kotlin: `isStartActivityAvailable(): Boolean`
pub fn is_start_activity_available() -> bool {
    activities_backend().is_some()
}

/// (stage 21) Starts the activity `intent` takes, as Android's `context.startActivity(intent)` does, in a task of its
/// own (`FLAG_ACTIVITY_NEW_TASK` added, as `openUri` and `openApp` start theirs): another app's screen — a map at a
/// place (`ACTION_VIEW` of a `geo:` URI), a message to send (`ACTION_SEND` with `EXTRA_TEXT`), a settings page
/// (`android.settings.…`), an app's own activity by its component. Where several apps take it and none is the
/// default, the system asks the user which. A `file:` URI as its data is given as a `content:` URI of KompozR's file
/// provider, readable by the app started (`FLAG_GRANT_READ_URI_PERMISSION`), as Android lets no file URI leave an
/// app. Called on the UI thread (a click's handler, an effect); it answers at once.
///
/// Android 11 and later show an app only the apps its manifest asks to see: starting an implicit intent doesn't need
/// it (the system finds every app that takes it), but [`resolve_activity`] and [`query_intent_activities`] see only
/// the apps the app's `[package.metadata.kompoz.android.queries]` names (`intents`, by action and data; `packages`,
/// by package), and an explicit component of another app should be named there too. The desktops and the web
/// answer [`StartActivityResult::Unsupported`] ([`is_start_activity_available`]).
///
/// ```text
/// val intent = Intent(Intent.ACTION_VIEW, "geo:0,0?q=Galata+Kulesi")
/// when (startActivity(intent)) {
///     StartActivityResult.Started -> {}
///     StartActivityResult.NoActivity -> snackbar.show("No maps app")
///     else -> {}
/// }
/// ```
///
/// Kotlin: `startActivity(intent: Intent): StartActivityResult`
pub fn start_activity(intent: &Intent) -> StartActivityResult {
    let Some(backend) = activities_backend() else { return StartActivityResult::Unsupported };
    let mut data = intent.to_data();
    data.flags |= Intent::FLAG_ACTIVITY_NEW_TASK;
    backend.start_activity(&data)
}

/// (stage 21) What starting `intent` would do, without starting it (Android's
/// `packageManager.resolveActivity(intent, MATCH_DEFAULT_ONLY)`): the one activity it would start
/// ([`IntentResolution::Package`]), the system's chooser where several take it and none is the default
/// ([`IntentResolution::Chooser`]), or nothing ([`IntentResolution::None`]; on the desktops and the web always). Only
/// the apps the app may see count (see [`start_activity`]). Answers at once.
///
/// Kotlin: `resolveActivity(intent: Intent): IntentResolution`
pub fn resolve_activity(intent: &Intent) -> IntentResolution {
    match activities_backend() {
        Some(b) => b.resolve_activity(&intent.to_data()),
        None => IntentResolution::None,
    }
}

/// (stage 21) Every activity that takes `intent` (Android's `packageManager.queryIntentActivities(intent,
/// MATCH_DEFAULT_ONLY)`): each one's component, label and whether it is the default, the default first; only the
/// apps the app may see (see [`start_activity`]); none on the desktops and the web. Answers at once.
///
/// Kotlin: `queryIntentActivities(intent: Intent): List<ResolvedActivity>`
pub fn query_intent_activities(intent: &Intent) -> Vec<ResolvedActivity> {
    let Some(b) = activities_backend() else { return Vec::new() };
    let mut found = b.query_intent_activities(&intent.to_data());
    // (the default first, the others in the system's order)
    found.sort_by_key(|a| !a.is_default);
    found
}

/// Android's `Context.startActivity` on KompozR's `Context` (`LocalContext.current`'s), as Compose code calls it.
pub trait ContextActivities {
    /// Starts the activity `intent` takes (see [`start_activity`]).
    ///
    /// Kotlin: `startActivity(intent: Intent): StartActivityResult`
    fn start_activity(&self, intent: &Intent) -> StartActivityResult;
}

impl ContextActivities for Context {
    fn start_activity(&self, intent: &Intent) -> StartActivityResult {
        start_activity(intent)
    }
}
