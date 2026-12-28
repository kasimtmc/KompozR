use kompoz::prelude::*;

// The app's settings in a Preferences DataStore: typed keys, the data collected as state, each change an edit (one
// atomic transaction, written off the UI thread). The app's store is `preferences_data_store("settings")`.
fn dark_theme() -> PreferencesKey<bool> {
    boolean_preferences_key("dark_theme")
}
fn grid_columns() -> PreferencesKey<i32> {
    int_preferences_key("grid_columns")
}

#[kompozable]
pub fn SettingsScreen(settings: DataStore<Preferences>) {
    let prefs = settings.data().collect_as_state(empty_preferences());
    let scope = remember_coroutine_scope();
    let dark = prefs.value().get(&dark_theme()).unwrap_or(false);
    let columns = prefs.value().get(&grid_columns()).unwrap_or(3);
    Column(
        content = {
            Button(
                on_click = {
                    let settings = settings.clone();
                    scope.launch({
                        if let Err(e) = settings.try_edit(|p| p.set(&dark_theme(), !dark)).await {
                            eprintln!("The setting wasn't saved: {e}");
                        }
                    });
                },
                content = { Text(if dark { "Dark theme: on" } else { "Dark theme: off" }) },
            );
            Button(
                on_click = {
                    let settings = settings.clone();
                    scope.launch({
                        // (`edit` throws what `try_edit` gives as an error, as Kotlin's)
                        settings
                            .edit(|p| {
                                let n = p.get(&grid_columns()).unwrap_or(3);
                                p.set(&grid_columns(), n + 1);
                            })
                            .await;
                    });
                },
                content = { Text(format!("{columns} columns")) },
            );
            Button(
                on_click = {
                    let settings = settings.clone();
                    scope.launch({
                        settings.edit(|p| *p -= &grid_columns()).await;
                    });
                },
                content = { Text("Reset the columns") },
            );
        },
    );
}
