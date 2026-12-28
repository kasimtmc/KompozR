use kompoz::prelude::*;

// A glass window of the app's own look: no system frame; its corners rounded, a soft shadow round it and the blur
// behind it as one frame style (one radius for all of them); its own title bar dragging it; resized from its edges.
#[kompozable]
pub fn GlassWindow(app: ApplicationScope) {
    Window(
        on_close_request = { app.exit_application() },
        title = "Glass".to_string(),
        undecorated = true,
        transparent = true,
        frame_style = WindowFrameStyle(corner_radius = 14.dp(), backdrop = WindowBackdrop::Blur),
        state = remember_window_state(size = DpSize(420.dp(), 280.dp())),
        content = |scope: &FrameWindowScope| {
            let blurred = LocalWindowBackdrop.current().is_blurred();
            Column(
                modifier =
                    Modifier.fill_max_size().background(Color::White.copy(alpha = if blurred { 0.3 } else { 0.9 })),
                content = || {
                    scope.WindowDraggableArea(
                        modifier = Modifier.fill_max_width().height(36.dp()),
                        content = || Text("Glass", modifier = Modifier.padding_sides(start = 12.dp(), top = 8.dp())),
                    );
                    Text("Content", modifier = Modifier.padding(12.dp()));
                },
            );
        },
    );
}
