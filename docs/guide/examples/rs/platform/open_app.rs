use kompoz::prelude::*;

// A message sent to the gallery app, then the gallery brought to the front, as the launcher opens it (its package
// named in the app's [package.metadata.kompoz.android.queries], so Android 11+ lets the app see it).
#[kompozable]
pub fn ShowInGallery(send: impl Fn() + Clone + 'static) {
    let mut status = remember(mutable_state_of(String::new()));
    Button(
        on_click = {
            send();
            status = match open_app("com.example.gallery") {
                OpenAppResult::Opened => String::new(),
                OpenAppResult::NotFound => "Install the gallery to see it there".to_string(),
                OpenAppResult::Unsupported => "Open the gallery yourself".to_string(),
                OpenAppResult::Failed(why) => format!("The gallery didn't open: {why}"),
            };
        },
        content = { Text("Show in the gallery") },
    );
    if !status.is_empty() {
        Text(status);
    }
}
