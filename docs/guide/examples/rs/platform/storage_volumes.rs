use kompoz::prelude::*;

// The drives a backup can go to: the removable ones, each with its free space, the list kept up to date as drives
// come and go; a line says what changed last.
#[kompozable]
pub fn BackupTargets() {
    let volumes = remember_storage_volumes();
    let mut last = remember(mutable_state_of(String::new()));
    StorageVolumeChangeHandler(|change| {
        last = match change {
            StorageVolumeChange::Mounted(v) => format!("{} plugged in", v.description),
            StorageVolumeChange::Unmounted(v) => format!("{} taken out", v.description),
            StorageVolumeChange::Changed(v) => format!("{} changed", v.description),
        };
    });
    Column(
        content = {
            let drives: Vec<StorageVolume> =
                volumes.get().into_iter().filter(|v| v.is_removable && v.is_mounted()).collect();
            if drives.is_empty() {
                Text("Plug in a drive");
            }
            for drive in drives {
                Text(format!("{}: {} MB free", drive.description, drive.free_bytes / 1_000_000));
            }
            Text(last);
        },
    );
}
