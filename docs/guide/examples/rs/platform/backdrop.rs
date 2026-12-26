use kompoz::prelude::*;
use std::sync::Arc;

// A frosted glass panel: a transparent window whose backdrop blurs what is behind it, its corners rounded; where the
// platform can't blur, a stronger tint of its own keeps its text readable.
#[kompozable]
pub fn GlassPanel(app: ApplicationScope) {
    Window(
        on_close_request = { app.exit_application() },
        title = "Glass".to_string(),
        transparent = true,
        undecorated = true,
        backdrop = WindowBackdrop::Blur.copy(corner_radius = 12.dp()),
        state = remember_window_state(size = DpSize(320.dp(), 200.dp())),
        content = {
            let blurred = LocalWindowBackdrop.current().is_blurred();
            let tint = Color::White.copy(alpha = if blurred { 0.2 } else { 0.85 });
            Box(
                modifier = Modifier
                    .fill_max_size()
                    .background(tint, shape = Arc::new(RoundedCornerShape(12.dp())))
                    .padding(16.dp()),
                content = { Text(if blurred { "Blurred behind" } else { "Just transparent" }) },
            );
        },
    );
}
