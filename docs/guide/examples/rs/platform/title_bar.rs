use kompoz::prelude::*;
use std::process::ExitCode;
use std::rc::Rc;

// A window of its own look: no system frame, its corners rounded and a soft shadow round it (KompozR's own), its
// own title bar; resized from its edges as any window (the band inside them is KompozR's).
#[kompozable]
pub fn Studio(app: ApplicationScope) {
    let state = remember_window_state(size = DpSize(640.dp(), 420.dp()));
    let close: Rc<dyn Fn()> = Rc::new(move || app.exit_application());
    Window(
        on_close_request = { close() },
        title = "Studio".to_string(),
        undecorated = true,
        transparent = true,
        corner_radius = 12.dp(),
        shadow = Some(ShapeShadow(16.dp(), alpha = 0.35)),
        state = state.clone(),
        content = move |scope: &FrameWindowScope| {
            Column(
                modifier = Modifier.fill_max_size().background(Color::White),
                content = || {
                    TitleBar(scope.clone(), state.clone(), close.clone());
                    Text("Content", modifier = Modifier.padding(16.dp()));
                },
            );
        },
    );
}

// The title bar: dragged, double-clicked (maximized, or what the desktop says) and right-clicked (the window's menu)
// as the system's; its buttons the app's, told to Windows as its own (Maximize: Windows 11's snap layouts).
#[kompozable]
pub fn TitleBar(scope: FrameWindowScope, state: WindowState, close: Rc<dyn Fn()>) {
    scope.WindowDraggableArea(
        modifier = Modifier.fill_max_width().height(40.dp()).background(Color(0xFFF3EDF7_i64)),
        content = || {
            Row(
                modifier = Modifier.fill_max_size(),
                vertical_alignment = Alignment::CenterVertically,
                content = || {
                    Text("Studio", modifier = Modifier.padding_sides(start = 12.dp()).weight(1.0));
                    let minimize = state.clone();
                    TextButton(
                        on_click = move || minimize.set_is_minimized(true),
                        modifier = Modifier.window_caption_button(WindowButton::Minimize),
                        content = || Text("–"),
                    );
                    let maximize = state.clone();
                    TextButton(
                        on_click = move || {
                            maximize.set_placement(match maximize.placement() {
                                WindowPlacement::Maximized => WindowPlacement::Floating,
                                _ => WindowPlacement::Maximized,
                            })
                        },
                        modifier = Modifier.window_caption_button(WindowButton::Maximize),
                        content = || Text("□"),
                    );
                    let close = close.clone();
                    TextButton(
                        on_click = move || close(),
                        modifier = Modifier.window_caption_button(WindowButton::Close),
                        content = || Text("×"),
                    );
                },
            );
        },
    );
}

pub fn main() -> ExitCode {
    application(kompozable_lambda!(|app: &ApplicationScope| Studio(app.clone())))
}
