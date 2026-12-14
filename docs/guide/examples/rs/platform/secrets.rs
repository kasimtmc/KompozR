use kompoz::prelude::*;

// A token kept in the system's secret store, under the app's id: its calls are async and give a Result, and a key
// with nothing kept reads as None.
#[kompozable]
pub fn TokenBox() {
    let store = remember(SecretStore::new());
    let scope = remember_coroutine_scope();
    let mut status = remember(mutable_state_of(String::new()));
    Column(
        content = {
            Button(
                on_click = {
                    let store = store.clone();
                    scope.launch({
                        status = match store.set_string("token", "abc123").await {
                            Ok(()) => "Saved".to_string(),
                            Err(e) => format!("Not saved: {e}"),
                        };
                    });
                },
                content = { Text("Save") },
            );
            Button(
                on_click = {
                    let store = store.clone();
                    scope.launch({
                        status = match store.get_string("token").await {
                            Ok(token) => format!("Token: {}", token.as_deref().unwrap_or("none")),
                            Err(e) => format!("Not read: {e}"),
                        };
                    });
                },
                content = { Text("Read") },
            );
            Button(
                on_click = {
                    let store = store.clone();
                    scope.launch({
                        status = match store.delete("token").await {
                            Ok(true) => "Deleted".to_string(),
                            Ok(false) => "Nothing to delete".to_string(),
                            Err(e) => format!("Not deleted: {e}"),
                        };
                    });
                },
                content = { Text("Delete") },
            );
            Text(status);
        },
    );
}
