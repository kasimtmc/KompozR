use kompoz::prelude::*;
use std::path::PathBuf;

// An inbox folder followed as files come and go (the system's own notifications, a burst told at once), its newest
// file shown selected in the file manager, the user's Downloads folder named, and the window taken full screen.
#[kompozable]
pub fn Inbox(folder: String) {
    let scope = remember_coroutine_scope();
    let mut seen = remember(mutable_state_of(Vec::<String>::new()));
    let mut newest = remember(mutable_state_of(None::<PathBuf>));
    let mut status = remember(mutable_state_of(String::new()));
    let fullscreen = LocalWindowFullscreen.current();
    FolderWatchEffect(
        folder,
        recursive = true,
        on_error = |e: FolderWatchError| status = format!("Can't watch: {e}"),
        on_events = |events: Vec<FolderEvent>| {
            let mut lines = seen.clone();
            for event in events {
                let line = match &event {
                    FolderEvent::Created(path) => {
                        newest = Some(path.clone());
                        format!("Added {}", path.display())
                    }
                    FolderEvent::Removed(path) => format!("Removed {}", path.display()),
                    FolderEvent::Modified(path) => format!("Changed {}", path.display()),
                    FolderEvent::Renamed { from, to } => format!("Renamed {} to {}", from.display(), to.display()),
                    FolderEvent::Overflowed => "Too much at once: look again".to_string(),
                };
                lines.push(line);
            }
            seen = lines;
        },
    );
    Column(
        content = {
            let downloads = user_directory(UserDirectory::Downloads);
            Text(format!("Downloads: {}", downloads.unwrap_or("none".into())));
            for line in seen.iter() {
                Text(line.clone());
            }
            Button(
                on_click = {
                    let newest = newest.clone();
                    scope.launch({
                        if let Some(file) = newest {
                            status = match show_in_folder(vec![file]).await {
                                Ok(()) => "Shown".to_string(),
                                Err(e) => format!("Not shown: {e}"),
                            };
                        }
                    });
                },
                content = { Text("Show the newest") },
            );
            Button(
                on_click = { fullscreen.toggle() },
                enabled = fullscreen.is_supported(),
                content = { Text(if fullscreen.is_fullscreen() { "Leave full screen" } else { "Full screen" }) },
            );
            Text(status);
        },
    );
}
