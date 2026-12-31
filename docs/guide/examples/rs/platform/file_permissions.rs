use kompoz::prelude::*;

// A folder's "Properties": its mode as `ls -l` writes it and its owner, and a button that keeps the folder's tree to
// its owner (chmod's `go-rwx` on every file and folder in it), its progress shown as it goes.
#[kompozable]
pub fn FolderProperties(folder: String) {
    let scope = remember_coroutine_scope();
    let mut mode = remember(mutable_state_of(permissions_of(&folder).map_or(0, |p| p.mode)));
    let mut progress = remember(mutable_state_of(0.0f32));
    let mut status = remember(mutable_state_of(String::new()));
    let owner = owner_of(&folder).ok();
    Column(
        content = {
            if is_permissions_available(PermissionsFeature::Mode) {
                Text(mode_to_string(mode));
            }
            if let Some(owner) = &owner {
                let user = owner.user.clone().or_else(|| owner.user_id.map(|id| id.to_string()));
                Text(format!("Owner: {}", user.unwrap_or_default()));
            }
            Button(
                on_click = {
                    let folder = folder.clone();
                    scope.launch({
                        let edit = ModeEdit::parse("go-rwx").expect("a mode's clauses");
                        let change = PermissionChange().with_mode(edit).with_recursive(true);
                        let changed = change_permissions(folder.clone(), change, |p| {
                            progress = p.done as f32 / p.total as f32;
                            true
                        })
                        .await;
                        status = match changed {
                            Ok(report) => format!("{} changed, {} refused", report.changed, report.failures.len()),
                            Err(e) => format!("Not changed: {e}"),
                        };
                        mode = permissions_of(&folder).map_or(0, |p| p.mode);
                    });
                },
                content = { Text("Only for me") },
            );
            LinearProgressIndicator(progress = { progress });
            Text(status);
        },
    );
}
