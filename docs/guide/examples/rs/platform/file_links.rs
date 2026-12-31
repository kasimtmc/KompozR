use kompoz::prelude::*;

// A folder put on another place: a symbolic link where the platform makes one (Windows' needs Developer Mode), a
// shortcut on Windows, and where the link made points.
#[kompozable]
pub fn LinkFolder(folder: String, at: String) {
    let mut status = remember(mutable_state_of(String::new()));
    Column(
        content = {
            if is_link_available(LinkFeature::SymbolicLink) {
                Button(
                    on_click = {
                        status = match create_symbolic_link(&at, &folder) {
                            Err(e) => format!("Not linked: {e}"),
                            Ok(()) if link_kind(&at) == Some(LinkKind::SymbolicLink) => format!(
                                "Linked to {}",
                                read_link(&at).map(|t| t.display().to_string()).unwrap_or_default(),
                            ),
                            Ok(()) => "Not a link".to_string(),
                        };
                    },
                    content = { Text("Link") },
                );
            } else {
                Text("Links need Developer Mode");
            }
            if is_link_available(LinkFeature::Shortcut) {
                Button(
                    on_click = {
                        let shortcut = Shortcut(&folder).with_description("My folder");
                        let lnk = format!("{at}.lnk");
                        status = match create_shortcut(&lnk, &shortcut) {
                            Ok(()) => format!(
                                "Shortcut to {}",
                                read_shortcut(&lnk).map(|s| s.target.display().to_string()).unwrap_or_default(),
                            ),
                            Err(e) => format!("No shortcut: {e}"),
                        };
                    },
                    content = { Text("Shortcut") },
                );
            }
            Text(status);
        },
    );
}
