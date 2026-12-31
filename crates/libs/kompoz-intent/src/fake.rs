//! A test's activities: the apps installed as a list, intents resolved against their filters as Android resolves an
//! activity's, the ones started written down.

use crate::activities::{IntentResolution, PlatformActivities, ResolvedActivity, StartActivityResult};
use crate::intent::{ComponentName, Intent, IntentData, IntentFilterData};
use std::sync::{Arc, Mutex, MutexGuard};

/// An activity of an app a [`FakeActivities`] has installed.
#[derive(Clone, PartialEq, Debug)]
pub struct FakeActivity {
    pub component: ComponentName,
    pub label: String,
    /// The intents it takes (its manifest's `<intent-filter>`s); an implicit intent reaches it only through a filter
    /// with `CATEGORY_DEFAULT`, as Android starts one.
    pub filters: Vec<IntentFilterData>,
    /// Whether other apps may start it (its manifest's `android:exported`).
    pub exported: bool,
    /// Whether the user made it the default among those that take an intent.
    pub is_default: bool,
    /// Whether the app may see it (Android 11+'s package visibility: its manifest's `<queries>`): resolving and
    /// querying find only those it may see, starting finds every one.
    pub visible: bool,
}

impl FakeActivity {
    /// An exported activity, visible, not a default, taking what `filters` take.
    pub fn new(component: ComponentName, label: &str, filters: Vec<IntentFilterData>) -> FakeActivity {
        FakeActivity { component, label: label.to_string(), filters, exported: true, is_default: false, visible: true }
    }
}

/// Activities a test installs (the process's backend while it is set: [`set_activities_backend`]
/// (crate::set_activities_backend)): what takes an intent as Android has it — an explicit intent its component
/// alone, an implicit one each activity with a filter that takes it with `CATEGORY_DEFAULT`, limited to its package
/// where it names one —, the one it starts the default or the only one (else the system's chooser), the intents
/// started kept in order ([`started`](Self::started)).
#[derive(Default)]
pub struct FakeActivities {
    installed: Mutex<Vec<FakeActivity>>,
    // (as the wire's bytes: an intent's extras are the UI thread's, these the backend's on any thread)
    started: Mutex<Vec<Vec<u8>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl FakeActivities {
    pub fn new() -> Arc<FakeActivities> {
        Arc::new(FakeActivities::default())
    }

    /// Installs `activity` (one of the same component replaced).
    pub fn install(&self, activity: FakeActivity) {
        let mut installed = lock(&self.installed);
        installed.retain(|a| a.component != activity.component);
        installed.push(activity);
    }

    /// Takes the app `package_name`'s activities away.
    pub fn uninstall(&self, package_name: &str) {
        lock(&self.installed).retain(|a| a.component.package_name() != package_name);
    }

    /// The intents started, in their order (as the backend was given them: `FLAG_ACTIVITY_NEW_TASK` added).
    pub fn started(&self) -> Vec<Intent> {
        let started = lock(&self.started);
        let read = |b: &Vec<u8>| crate::wire::read_intent(&mut kompoz_platform_sys::bundle_wire::WireReader::new(b));
        started.iter().filter_map(read).map(Intent::from_data).collect()
    }

    /// The activities that take `intent`, those the app can't see too where `all`.
    fn takers(&self, intent: &IntentData, all: bool) -> Vec<FakeActivity> {
        let installed = lock(&self.installed);
        let visible = installed.iter().filter(|a| all || a.visible);
        if let Some(c) = &intent.component {
            return visible.filter(|a| a.component == *c).cloned().collect();
        }
        let mut implicit = intent.clone();
        if !implicit.categories.iter().any(|c| c == Intent::CATEGORY_DEFAULT) {
            implicit.categories.push(Intent::CATEGORY_DEFAULT.to_string());
        }
        visible
            .filter(|a| intent.package.as_ref().is_none_or(|p| a.component.package_name() == *p))
            .filter(|a| a.exported && a.filters.iter().any(|f| f.matches(&implicit)))
            .cloned()
            .collect()
    }

    fn resolution(found: &[FakeActivity]) -> IntentResolution {
        match found {
            [] => IntentResolution::None,
            [one] => IntentResolution::Package(one.component.clone()),
            several => match several.iter().find(|a| a.is_default) {
                Some(d) => IntentResolution::Package(d.component.clone()),
                None => IntentResolution::Chooser,
            },
        }
    }
}

impl PlatformActivities for FakeActivities {
    fn start_activity(&self, intent: &IntentData) -> StartActivityResult {
        let found = self.takers(intent, true);
        if found.is_empty() {
            return StartActivityResult::NoActivity;
        }
        if intent.component.is_some() && found.iter().all(|a| !a.exported) {
            return StartActivityResult::Failed(format!(
                "java.lang.SecurityException: Permission Denial: starting {} not exported",
                Intent::from_data(intent.clone())
            ));
        }
        lock(&self.started).push(crate::wire::intent_bytes(intent));
        StartActivityResult::Started
    }

    fn resolve_activity(&self, intent: &IntentData) -> IntentResolution {
        FakeActivities::resolution(&self.takers(intent, false))
    }

    fn query_intent_activities(&self, intent: &IntentData) -> Vec<ResolvedActivity> {
        let found = self.takers(intent, false);
        let resolved = FakeActivities::resolution(&found);
        found
            .into_iter()
            .map(|a| ResolvedActivity {
                is_default: resolved == IntentResolution::Package(a.component.clone()),
                component: a.component,
                label: a.label,
            })
            .collect()
    }
}
