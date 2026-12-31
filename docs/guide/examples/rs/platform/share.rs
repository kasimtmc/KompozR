use kompoz::prelude::*;

// A photo's "Share" button, there only where the system has a share sheet: the photo and a line about it handed to
// the sheet, which sends them to the app or device the user picks.
#[kompozable]
pub fn SharePhoto(photo: String) {
    let scope = remember_coroutine_scope();
    let mut status = remember(mutable_state_of(String::new()));
    Column(
        content = {
            if is_share_available() {
                Button(
                    on_click = {
                        let photo = photo.clone();
                        scope.launch({
                            let items = vec![ShareItem::File(photo.into()), ShareItem::Text("Our cat".into())];
                            status = match share(items, Some("Share the photo".into())).await {
                                Ok(()) => "Shared".to_string(),
                                Err(e) => format!("Not shared: {e}"),
                            };
                        });
                    },
                    content = { Text("Share") },
                );
            } else {
                Text("No share sheet here");
            }
            Text(status);
        },
    );
}
