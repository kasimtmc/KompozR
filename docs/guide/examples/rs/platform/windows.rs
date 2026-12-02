use kompoz::prelude::*;
use std::process::ExitCode;
use std::rc::Rc;

// An app of a window and a tray icon; the window can be closed and opened again from the tray.
#[kompozable]
pub fn Messenger(app: ApplicationScope) {
    let open = remember(|| mutable_state_of(true));
    let tray = remember_tray_state();
    Tray(
        icon = Rc::new(ColorPainter(Color(0xFF6750A4_i64))),
        state = tray.clone(),
        tooltip = Some("Messenger".to_string()),
        on_action = || open.set(true),
        menu = |menu: &MenuScope| {
            menu.Item(text = "Open".to_string(), on_click = || open.set(true));
            menu.Item(text = "Quit".to_string(), on_click = || app.exit_application());
        },
    );
    if open.get() {
        Window(
            on_close_request = || open.set(false),
            title = "Messenger".to_string(),
            state = remember_window_state(size = DpSize(400.dp(), 300.dp())),
            content = |_: &FrameWindowScope| {
                // A notification, through the tray icon's state.
                Button(
                    on_click = || {
                        tray.send_notification(Notification::new("Messenger", "A new message", NotificationType::Info))
                    },
                    content = || Text("Notify"),
                );
            },
        );
    }
}

pub fn main() -> ExitCode {
    // (a plain function's closure calling a composable: kompozable_lambda!)
    application(kompozable_lambda!(|app: &ApplicationScope| Messenger(app.clone())))
}
