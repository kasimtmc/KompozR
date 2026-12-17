use kompoz::prelude::*;

#[kompozable]
pub fn SyncStatus(sent: i32, total: i32, slow: bool) {
    // Every text in SmoothText glides to its new height when it wraps to more lines or back; what is below it
    // moves with it instead of jumping.
    SmoothText(
        content = {
            Column(
                modifier = Modifier.width(200.dp()),
                content = {
                    let note = if slow { " · the connection is slow, this may take a while" } else { "" };
                    Text(format!("Sent {sent} of {total}{note}"));
                    // This one crossfades its words too: for a text that changes now and then.
                    SmoothText(
                        transition = TextTransitionDefaults::crossfade(),
                        content = {
                            Text(if sent == total { "Done" } else { "Syncing" });
                        },
                    );
                },
            );
        },
    );
}
