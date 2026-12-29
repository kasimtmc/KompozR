use kompoz::prelude::*;
use std::rc::Rc;

// A player whose window draws its own frame where the desktop asks for it (Yurt), the system's elsewhere: one line;
// KompozR's title bar above the content.
#[kompozable]
pub fn Player(app: ApplicationScope) {
    Window(
        on_close_request = { app.exit_application() },
        title = "Player".to_string(),
        transparent = true,
        backdrop = WindowBackdrop::Blur,
        own_frame = true,
        content = |_: &FrameWindowScope| Text("Now playing", modifier = Modifier.padding(16.dp())),
    );
}

// A file manager placing the bar itself: in its theme, on its own glass, its tabs in the bar's middle; where the
// window has no frame of its own (outside Yurt) the bar is nothing and the tabs stay above the content.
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
                Row(content = move || {
                    for (i, name) in ["Home", "Downloads"].into_iter().enumerate() {
                        let on = selected.clone();
                        FilterChip(
                            selected = selected.get() == i,
                            on_click = move || on.set(i),
                            label = move || Text(name),
                        );
                    }
                });
            });
        })
    };
    let colors = MaterialTheme::color_scheme();
    Column(
        modifier = Modifier.fill_max_size().background(colors.surface.copy(alpha = 0.75)),
        content = move || {
            WindowTitleBar(content_color = colors.on_surface, content = Some(tabs.clone()));
            if !frame.is_title_bar_shown() {
                tabs();
            }
            Text(if selected.get() == 0 { "Home" } else { "Downloads" }, modifier = Modifier.padding(16.dp()));
        },
    );
}
