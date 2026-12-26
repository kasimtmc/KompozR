use kompoz::prelude::*;

// Frosted glass behind a normal window: the system's title bar and frame kept, the system blurring what is behind
// the window's content (Mica on Windows 11, a blur on KDE Plasma and macOS); where it can't, a stronger tint of its
// own keeps the text readable.
#[kompozable]
pub fn GlassNotes(app: ApplicationScope) {
    Window(
        on_close_request = { app.exit_application() },
        title = "Notes".to_string(),
        transparent = true,
        backdrop = WindowBackdrop::Mica,
        state = remember_window_state(size = DpSize(480.dp(), 320.dp())),
        content = {
            let blurred = LocalWindowBackdrop.current().is_blurred();
            let tint = Color::White.copy(alpha = if blurred { 0.25 } else { 0.9 });
            Column(
                modifier = Modifier.fill_max_size().background(tint).padding(16.dp()),
                content = {
                    Text("Notes");
                    Text(if blurred { "The desktop shows through, blurred" } else { "Just transparent here" });
                },
            );
        },
    );
}
