use kompoz::prelude::*;
use std::path::PathBuf;

// An app keeping APK backups, opened by another app asking for a file (GET_CONTENT): each backup shown with the
// name and version its APK says, the one tapped given back to the asking app; Cancel gives nothing.
#[kompozable]
pub fn ApkPicker(apks: Vec<String>) {
    let request = remember(content_request());
    let mut status = remember(mutable_state_of(String::new()));
    Column(
        content = {
            match &request {
                None => Text("Opened by the user"),
                Some(request) if request.accepts("application/vnd.android.package-archive") => {
                    for apk in apks.clone() {
                        let info = remember_keyed(
                            apk.clone(),
                            if is_apk_available() { apk_info(&apk, None).ok() } else { None },
                        );
                        let label = match &info {
                            Some(info) => format!("{} {}", info.label, info.version_name.clone().unwrap_or_default()),
                            None => apk.clone(),
                        };
                        Button(
                            on_click = {
                                status = match finish_content_request(&[PathBuf::from(&apk)]) {
                                    Ok(()) => "Given".to_string(),
                                    Err(e) => format!("Not given: {e}"),
                                };
                            },
                            content = { Text(label.clone()) },
                        );
                    }
                    TextButton(
                        on_click = {
                            status = if cancel_content_request().is_ok() { "Cancelled" } else { "Not cancelled" }
                                .to_string();
                        },
                        content = { Text("Cancel") },
                    );
                }
                Some(_) => Text("It asks for something else"),
            }
            Text(status);
        },
    );
}
