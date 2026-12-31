use kompoz::prelude::*;
use std::rc::Rc;

// A player whose window draws its own frame where the desktop asks for it (Yurt), the system's elsewhere: one line;
// KompozR's title bar above the content, in the colors of the app's theme (nothing else to do).
#[kompozable]
pub fn Player(app: ApplicationScope) {
    Window(
        on_close_request = { app.exit_application() },
        title = "Player".to_string(),
        transparent = true,
        backdrop = WindowBackdrop::Blur,
        own_frame = true,
        content = |_: &FrameWindowScope| {
            let scheme = if is_system_in_dark_theme() { dark_color_scheme() } else { light_color_scheme() };
            MaterialTheme(
                color_scheme = scheme,
                content = || Text("Now playing", modifier = Modifier.padding(16.dp())),
            );
        },
    );
}

// A file manager placing the bar itself, in its theme: its tabs in the bar, lined up with its main area (the glass
// above its side bar left empty), its panels below the bar; where the window has no frame of its own (outside Yurt)
// the bar is nothing and the tabs stay above the content.
#[kompozable]
pub fn Files(app: ApplicationScope) {
    Window(
        on_close_request = { app.exit_application() },
        title = "Files".to_string(),
        transparent = true,
        backdrop = WindowBackdrop::Blur,
        own_frame = true,
        state = remember_window_state(size = DpSize(800.dp(), 560.dp())),
        content = |_: &FrameWindowScope| MaterialTheme(content = || FilesContent()),
    );
}

#[kompozable]
fn FilesContent() {
    let frame = LocalWindowFrame.current();
    let selected = remember(|| mutable_state_of(0usize));
    let tabs: Rc<dyn Fn()> = {
        let selected = selected.clone();
        Rc::new(move || {
            let selected = selected.clone();
            kompozable_block!({
                let selected = selected.clone();
                Row(
                    modifier = Modifier.padding_sides(start = 200.dp()),
                    content = move || {
                        for (i, name) in ["Home", "Downloads"].into_iter().enumerate() {
                            let on = selected.clone();
                            FilterChip(
                                selected = selected.get() == i,
                                on_click = move || on.set(i),
                                label = move || Text(name),
                            );
                        }
                    },
                );
            });
        })
    };
    let colors = MaterialTheme::color_scheme();
    let panel = colors.surface.copy(alpha = 0.6);
    Column(
        modifier = Modifier.fill_max_size(),
        content = move || {
            WindowTitleBar(content = Some(tabs.clone()));
            if !frame.is_title_bar_shown() {
                tabs();
            }
            let selected = selected.clone();
            Row(
                modifier = Modifier.fill_max_size().padding(8.dp()),
                content = move || {
                    let round = RoundedCornerShape(12.dp());
                    Box(modifier = Modifier.width(192.dp()).fill_max_height().background_with(panel, round.clone()));
                    let selected = selected.clone();
                    Box(
                        modifier = Modifier.padding_sides(start = 8.dp()).fill_max_size().background_with(panel, round),
                        content = move || {
                            let page = if selected.get() == 0 { "Home" } else { "Downloads" };
                            Text(page, modifier = Modifier.padding(16.dp()));
                        },
                    );
                },
            );
        },
    );
}
