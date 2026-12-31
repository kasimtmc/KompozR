use kompoz::prelude::*;

// A file manager's trash: a file moved there, what the trash holds, an item put back (beside its place, under
// another name, where that is taken now), an item deleted for good, and the trash emptied.
#[kompozable]
pub fn TrashPlace(file: String) {
    let scope = remember_coroutine_scope();
    let mut items = remember(mutable_state_of(Vec::<TrashItem>::new()));
    let mut listed = remember(mutable_state_of(0));
    let mut status = remember(mutable_state_of(String::new()));
    LaunchedEffect(listed, {
        items = trashed_items().await.unwrap_or_default();
    });
    Column(
        content = {
            if is_trash_available(TrashFeature::MoveToTrash) {
                Button(
                    on_click = {
                        let file = file.clone();
                        scope.launch({
                            status = match move_to_trash([&file]).await {
                                Ok(()) => "Moved to the trash".to_string(),
                                Err(e) => format!("Not moved: {e}"),
                            };
                            listed += 1;
                        });
                    },
                    content = { Text("Move to Trash") },
                );
            }
            for item in items.clone() {
                Button(
                    on_click = {
                        let (item, file) = (item.clone(), file.clone());
                        scope.launch({
                            status = match restore_from_trash(item.clone()).await {
                                Ok(_) => format!("Restored {}", item.name),
                                Err(e) => {
                                    let other = format!("{file} (restored)");
                                    match restore_from_trash_to(item, &other).await {
                                        Ok(_) => format!("Restored as {other}"),
                                        Err(_) => format!("Not restored: {e}"),
                                    }
                                }
                            };
                            listed += 1;
                        });
                    },
                    content = { Text(format!("Restore {}", item.name)) },
                );
                Button(
                    on_click = {
                        let item = item.clone();
                        scope.launch({
                            status = match delete_permanently([item.clone()]).await {
                                Ok(()) => format!("Deleted {}", item.name),
                                Err(e) => format!("Not deleted: {e}"),
                            };
                            listed += 1;
                        });
                    },
                    content = { Text(format!("Delete {}", item.name)) },
                );
            }
            if !items.is_empty() && is_trash_available(TrashFeature::Empty) {
                Button(
                    on_click = {
                        scope.launch({
                            status = if empty_trash().await.is_ok() { "Emptied" } else { "Not emptied" }.to_string();
                            listed += 1;
                        });
                    },
                    content = { Text("Empty Trash") },
                );
            }
            Text(status);
        },
    );
}
