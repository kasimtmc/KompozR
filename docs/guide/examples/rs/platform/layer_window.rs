use kompoz::prelude::*;

// A panel along the top of the screen that keeps the other windows out of its 36 dp, and a launcher in the middle of it
// that takes the keyboard as it is clicked, Escape closing it. The panel's 8 dp margin keeps it 8 dp in from the top,
// the left and the right of the screen.
#[kompozable]
pub fn Shell(app: ApplicationScope) {
    let mut launcher = remember(mutable_state_of(false));
    Window(
        on_close_request = { app.exit_application() },
        title = "Panel".to_string(),
        layer = Some(named_args!(WindowLayer(
            anchor = LayerAnchor::Top,
            level = LayerLevel::Top,
            keyboard = LayerKeyboard::None,
            reserve_space = true,
            margin = 8.dp()
        ))),
        state = remember_window_state(size = DpSize(800.dp(), 36.dp())),
        content = |_: &FrameWindowScope| {
            Row(
                modifier = Modifier.fill_max_size().background(Color(0xFF202030_i64)),
                content = || {
                    Button(on_click = launcher = true, content = { Text("Apps") });
                },
            );
        },
    );
    if launcher {
        Window(
            on_close_request = launcher = false,
            title = "Launcher".to_string(),
            layer = Some(named_args!(WindowLayer(
                anchor = LayerAnchor::Center,
                level = LayerLevel::Overlay,
                keyboard = LayerKeyboard::OnDemand,
                close_on_escape = true
            ))),
            state = remember_window_state(size = DpSize(480.dp(), 320.dp())),
            content = |_: &FrameWindowScope| {
                Column(
                    modifier = Modifier.fill_max_size().background(Color::White).padding(16.dp()),
                    content = || Text("Type to search; Escape closes"),
                );
            },
        );
    }
}
