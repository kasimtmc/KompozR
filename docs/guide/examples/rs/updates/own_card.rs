use kompoz::prelude::*;
use kompoz::updater::app_update_status;

// A card of the app's own on the same holder as AppUpdateCard: the library's words for the state, the app's own
// buttons. A restart waits while the app copies files (the update is in place, the running copy is the old one).
#[kompozable]
pub fn UpdatesRow(copying: bool) {
    let update = remember_app_update_state();
    Column(
        content = {
            Text(format!("{} {}", update.app_name(), update.current_version()));
            if let Some(status) = app_update_status(update.clone()) {
                Text(status);
            }
            match update.state() {
                AppUpdateState::Available(_) => {
                    let u = update.clone();
                    Button(on_click = move || u.update(), content = { Text("Update") });
                }
                AppUpdateState::Downloading { .. } => {
                    let fraction = update.fraction().unwrap_or(0.0);
                    LinearProgressIndicator(progress = move || fraction);
                }
                AppUpdateState::RestartRequired { .. } => {
                    let u = update.clone();
                    Button(on_click = move || u.restart(), enabled = !copying, content = { Text("Restart") });
                }
                _ => {
                    let u = update.clone();
                    Button(on_click = move || u.check(), enabled = !update.busy(), content = { Text("Check") });
                }
            }
        },
    );
}
