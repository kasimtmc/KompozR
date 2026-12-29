use kompoz::prelude::*;
use kompoz::updater::AppUpdateCard;

// The app's updater, made once as the app starts (on the UI thread): its manifest's
// [package.metadata.kompoz.updates], read at build time by app_updates!().
pub fn app_update_manager() -> AppUpdateManager {
    AppUpdateManagerFactory::create(kompoz::app_updates!())
}

// The Settings screen: the updater given to what it shows, and the ready-made card — the app's name and version, its
// state ("Notes is up to date", "Notes 1.3.0 is out", the download's progress), Check, Update or Restart, the
// release notes and the switch of the automatic checks.
#[kompozable]
pub fn SettingsScreen(updates: AppUpdateManager) {
    KompozitionLocalProvider(
        &[LocalAppUpdateManager.provides(updates)],
        content = {
            Column(
                modifier = Modifier.padding(16.dp()),
                vertical_arrangement = Arrangement::spaced_by(12.dp()),
                content = {
                    Text("Settings", style = MaterialTheme::typography().title_large);
                    AppUpdateCard();
                },
            );
        },
    );
}
