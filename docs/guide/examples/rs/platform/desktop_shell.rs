use kompoz::prelude::*;

// A file manager's desktop pieces: it is the desktop's file manager (another app's "show in folder" shown here),
// opens the user's terminal in the folder, makes a picture the wallpaper where the system lets it, and keeps the
// device awake while a copy runs.
#[kompozable]
pub fn ShellActions(folder: String, picture: String) {
    let scope = remember_coroutine_scope();
    let mut status = remember(mutable_state_of(String::new()));
    let mut lock = remember(mutable_state_of(None::<WakeLock>));
    FileManagerService(
        on_request = |request: FileManagerRequest| {
            let shown: Vec<String> = request.paths().iter().map(|p| p.display().to_string()).collect();
            status = format!("Asked to show {}", shown.join(", "));
        },
    );
    Column(
        content = {
            if is_terminal_available() {
                let name = default_terminal().map(|t| t.name).unwrap_or_else(|| "terminal".to_string());
                Button(
                    on_click = {
                        status = match open_terminal(&folder) {
                            Ok(()) => "Terminal opened".to_string(),
                            Err(e) => format!("No terminal: {e}"),
                        };
                    },
                    content = { Text(format!("Open {name} here")) },
                );
            }
            for target in [WallpaperTarget::Desktop, WallpaperTarget::LockScreen, WallpaperTarget::Both] {
                if is_wallpaper_target_supported(target) {
                    Button(
                        on_click = {
                            let picture = picture.clone();
                            scope.launch({
                                status = match set_wallpaper(picture, target).await {
                                    Ok(()) => format!("Wallpaper set: {target:?}"),
                                    Err(e) => format!("Not set: {e}"),
                                };
                            });
                        },
                        content = { Text(format!("Set as wallpaper: {target:?}")) },
                    );
                }
            }
            if is_wake_lock_available() {
                match lock.clone() {
                    None => Button(
                        on_click = {
                            lock = acquire_wake_lock("Copying the photos").ok();
                            status = if lock.is_some() { "Kept awake" } else { "Not kept awake" }.to_string();
                        },
                        content = { Text("Keep awake while copying") },
                    ),
                    Some(held) => Button(
                        on_click = {
                            held.release();
                            lock = None;
                            status = "Copy done".to_string();
                        },
                        content = { Text("Done copying") },
                    ),
                }
            }
            Text(status);
        },
    );
}
