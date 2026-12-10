use kompoz::prelude::*;

// A note shown once the user proved it is them. While it is shown, screenshots, recordings and the recents screen
// don't have the window; as the swipe to the recents screen starts, the note is covered.
#[kompozable]
pub fn LockedNote(note: String) {
    let authenticator = LocalAuthenticator.current();
    let scope = remember_coroutine_scope();
    let in_front = remember_is_top_resumed_activity();
    let mut open = remember(mutable_state_of(false));
    let mut status = remember(mutable_state_of("Locked".to_string()));
    Column(
        content = {
            if open {
                Text(if in_front { note.clone() } else { "•••".to_string() }, modifier = Modifier.secure_window());
                Button(on_click = open = false, content = { Text("Lock") });
            } else {
                Text(status);
                Button(
                    on_click = {
                        scope.launch({
                            let result = authenticator.authenticate(AuthenticationRequest("Show the note")).await;
                            open = result.is_succeeded();
                            status = match result {
                                AuthenticationResult::Failed { reason, .. } => format!("Not unlocked: {reason:?}"),
                                _ => "Locked".to_string(),
                            };
                        });
                    },
                    content = { Text("Unlock") },
                );
            }
        },
    );
}
