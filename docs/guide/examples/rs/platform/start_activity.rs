use kompoz::prelude::*;

// A place shown in the user's maps app (whichever views a geo: URI; the button only where one does), and a note
// sent to an app the user picks; the apps that view the place listed.
#[kompozable]
pub fn PlaceActions(place: String, note: String) {
    let context = LocalContext.current();
    let view = remember_keyed(
        place.clone(),
        Intent::with_action_and_data(Some(Intent::ACTION_VIEW), Some(&format!("geo:0,0?q={place}"))),
    );
    let apps = remember_keyed(view.clone(), query_intent_activities(&view));
    let mut status = remember(mutable_state_of(String::new()));
    Column(
        content = {
            if !is_start_activity_available() {
                Text("Open a map yourself");
            } else if resolve_activity(&view) != IntentResolution::None {
                let (map_context, map_view) = (context.clone(), view.clone());
                Button(
                    on_click = {
                        status = match map_context.start_activity(&map_view) {
                            StartActivityResult::Started => String::new(),
                            StartActivityResult::NoActivity => "No maps app".to_string(),
                            other => format!("The map didn't open: {other}"),
                        };
                    },
                    content = { Text("Show on the map") },
                );
                let (send_context, note) = (context.clone(), note.clone());
                Button(
                    on_click = {
                        let send = Intent::with_action(Some(Intent::ACTION_SEND))
                            .set_type(Some("text/plain".to_string()))
                            .put_extra(Intent::EXTRA_TEXT, note.clone());
                        send_context.start_activity(&send);
                    },
                    content = { Text("Send the note") },
                );
            }
            for app in apps.iter() {
                Text(if app.is_default { format!("{} (default)", app.label) } else { app.label.clone() });
            }
            if !status.is_empty() {
                Text(status);
            }
        },
    );
}
