use kompoz::prelude::*;

// A note's "Save": the file noted in the system's recent files list (the file manager's "Recent", the taskbar's and
// the dock's lists), the list read back below the button, and a file of it forgotten.
#[kompozable]
pub fn SaveAndRemember(note: String) {
    let scope = remember_coroutine_scope();
    let mut recent = remember(mutable_state_of(Vec::<RecentFile>::new()));
    let mut status = remember(mutable_state_of(String::new()));
    Column(
        content = {
            if is_recent_files_available(RecentFilesFeature::Add) {
                Button(
                    on_click = {
                        let note = note.clone();
                        scope.launch({
                            let options = RecentFileOptions().with_groups(vec!["notes".to_string()]);
                            status = match add_recent_file_with(note, options).await {
                                Ok(()) => "Saved".to_string(),
                                Err(e) => format!("Not noted: {e}"),
                            };
                            recent = recent_files().await.unwrap_or_default();
                        });
                    },
                    content = { Text("Save") },
                );
            }
            for file in recent.clone() {
                Text(format!("{} ({})", file.path.display(), file.mime_type));
            }
            if !recent.is_empty() && is_recent_files_available(RecentFilesFeature::Remove) {
                Button(
                    on_click = {
                        let note = note.clone();
                        scope.launch({
                            let _ = remove_recent_file(note).await;
                            recent = recent_files().await.unwrap_or_default();
                            status = "Forgotten".to_string();
                        });
                    },
                    content = { Text("Forget it") },
                );
            }
            Text(status);
        },
    );
}
