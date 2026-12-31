use kompoz::prelude::*;

// A file's "Open with" list: the apps the system has for it (the default first), the file opened with the one
// pressed, the system's own chooser where it has one, and the app pressed last made the default for its type.
#[kompozable]
pub fn OpenWithList(file: String) {
    let scope = remember_coroutine_scope();
    let mut apps = remember(mutable_state_of(Vec::<AppInfo>::new()));
    let mut chosen = remember(mutable_state_of(None::<AppInfo>));
    let mut status = remember(mutable_state_of(String::new()));
    LaunchedEffect(file.clone(), {
        match apps_for(&file).await {
            Ok(found) => apps = found,
            Err(e) => {
                apps = Vec::new();
                status = format!("No apps: {e}");
            }
        }
    });
    Column(
        content = {
            for app in apps.clone() {
                Button(
                    on_click = {
                        chosen = Some(app.clone());
                        let (app, file) = (app.clone(), file.clone());
                        scope.launch({
                            status = match open_with(&app.id, [&file]).await {
                                Ok(()) => format!("Opened with {}", app.name),
                                Err(e) => format!("Not opened: {e}"),
                            };
                        });
                    },
                    content = {
                        Text(if app.is_default { format!("{} (default)", app.name) } else { app.name.clone() });
                    },
                );
            }
            if is_open_with_available(OpenWithFeature::ChooseApp) {
                Button(
                    on_click = {
                        let file = file.clone();
                        scope.launch({
                            if choose_app_for(&file).await.is_err() {
                                status = "No other app chosen".to_string();
                            }
                        });
                    },
                    content = { Text("Another app…") },
                );
            }
            if let Some(app) = chosen.clone()
                && !app.is_default
                && is_open_with_available(OpenWithFeature::SetDefault)
            {
                Button(
                    on_click = {
                        let (app, file) = (app.clone(), file.clone());
                        scope.launch({
                            let made = set_default_app(&app.id, mime_type_of(&file)).await;
                            if made.is_ok()
                                && let Ok(found) = apps_for(&file).await
                            {
                                apps = found;
                            }
                            status = match made {
                                Ok(()) => format!("{} opens these now", app.name),
                                Err(_) => "Not made default".to_string(),
                            };
                        });
                    },
                    content = { Text(format!("Always use {}", app.name)) },
                );
            }
            Text(status);
        },
    );
}
