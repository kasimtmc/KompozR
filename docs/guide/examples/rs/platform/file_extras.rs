use kompoz::prelude::*;

// A file manager's row of a file: its thumbnail from the cache the desktop's apps share (else its type's icon from
// the icon theme), its owner changed by the app's helper run as root (the user asked by the desktop first), and its
// folder pinned to the home screen or the desktop.
#[kompozable]
pub fn FileExtras(file: String, helper: String) {
    let scope = remember_coroutine_scope();
    let mut status = remember(mutable_state_of(String::new()));
    let thumbnail = remember_keyed(file.clone(), find_thumbnail(&file, ThumbnailSize::Normal));
    let icon = remember_keyed(file.clone(), if thumbnail.is_none() { file_type_icon(&file, 48, 1) } else { None });
    Column(
        content = {
            Text(match (&thumbnail, &icon) {
                (Some(t), _) => format!("Thumbnail {:?}", t.size),
                (None, Some(_)) => "Its type's icon".to_string(),
                (None, None) => "No icon".to_string(),
            });
            if is_privileged_available(PrivilegedFeature::RunHelper) {
                Button(
                    on_click = {
                        let (helper, file) = (helper.clone(), file.clone());
                        scope.launch({
                            status = match run_privileged(helper, vec![file], Vec::new()).await {
                                Ok(output) if output.exit_code == 0 => "Owner set".to_string(),
                                Ok(output) => format!("Not set: exit code {}", output.exit_code),
                                Err(e) => format!("Not set: {e}"),
                            };
                        });
                    },
                    content = { Text("Make it mine") },
                );
            }
            if is_request_pin_shortcut_supported() {
                Button(
                    on_click = {
                        let shortcut = ShortcutInfo("downloads", "Downloads", "raf://folder/Downloads");
                        status = match request_pin_shortcut(&shortcut) {
                            Ok(()) => "Shortcut added".to_string(),
                            Err(e) => format!("No shortcut: {e}"),
                        };
                    },
                    content = { Text("Add Downloads to the home screen") },
                );
            }
            Text(status);
        },
    );
}
