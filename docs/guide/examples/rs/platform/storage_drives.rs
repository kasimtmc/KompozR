use kompoz::prelude::*;

// A file manager's drives: each one something can be done to, with the buttons its state offers. An eject is "safely
// remove" (every volume on the drive unmounted first); a busy drive says who keeps it so.
#[kompozable]
pub fn Drives() {
    let volumes = remember_storage_volumes();
    let storage = LocalStorageManager.current();
    let scope = remember_coroutine_scope();
    let mut status = remember(mutable_state_of(String::new()));
    Column(
        content = {
            for volume in volumes.get().into_iter().filter(|v| !v.actions.is_empty()) {
                Text(volume.description.clone());
                if volume.can(StorageVolumeAction::Mount) {
                    Button(
                        on_click = {
                            let (storage, volume) = (storage.clone(), volume.clone());
                            scope.launch({
                                status = match storage.mount(&volume).await {
                                    Ok(directory) => format!("Mounted at {directory}"),
                                    Err(e) => format!("Not mounted: {e}"),
                                };
                            });
                        },
                        content = { Text("Mount") },
                    );
                }
                if volume.can(StorageVolumeAction::Eject) {
                    Button(
                        on_click = {
                            let (storage, volume) = (storage.clone(), volume.clone());
                            scope.launch({
                                status = match storage.eject(&volume).await {
                                    Ok(()) => "Safe to remove".to_string(),
                                    Err(e) => format!("Not ejected: {e}"),
                                };
                            });
                        },
                        content = { Text("Eject") },
                    );
                }
            }
            Text(status);
        },
    );
}
