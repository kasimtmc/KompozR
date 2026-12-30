use kompoz::prelude::*;

// A desktop portal's file chooser: no window of its own; each request (the parent_window the portal hands it) opens a
// dialog over the window of the app that asked, Close alone in its title bar, gone once closed. The effect reading
// the requests keeps the application running while no dialog is open.
#[kompozable]
pub fn FileChooserPortal(requests: Channel<String>) {
    let dialogs = remember(mutable_state_list_of(Vec::<String>::new()));
    let opened = dialogs.clone();
    LaunchedEffect((), async move {
        requests.consume_each(|parent| opened.add(parent)).await;
    });
    // (one dialog for each window that asks)
    for parent in dialogs.to_vec() {
        let dialogs = dialogs.clone();
        key(&parent.clone(), move || {
            let (dialogs, closed) = (dialogs.clone(), parent.clone());
            Window(
                on_close_request = move || dialogs.retain(|p| *p != closed),
                title = "Open a file".to_string(),
                state = remember_window_state(size = DpSize(640.dp(), 420.dp())),
                minimizable = false,
                maximizable = false,
                foreign_parent = ForeignParent::parse(&parent),
                content = |_: &FrameWindowScope| Text("Files"),
            );
        });
    }
}
