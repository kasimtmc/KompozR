use kompoz::prelude::*;

// A page that scales with its window: padding and title between a floor and a ceiling, actions hidden by
// priority as the window narrows, lines no wider than reads well.
#[kompozable]
pub fn ArticlePage(body: String, on_share: impl Fn() + Clone + 'static) {
    SmoothScaling(
        content = move || {
            Column(
                modifier = Modifier.padding(fluid(8.dp(), 24.dp())),
                vertical_arrangement = Arrangement::spaced_by(fluid(8.dp(), 16.dp())),
                content = || {
                    Text("Smooth scaling", font_size = fluid_sp(20.sp(), 32.sp()));
                    AdaptiveRow(
                        overflow = Overflow::HideByPriority,
                        content = || {
                            Button(
                                on_click = on_share.clone(),
                                modifier = Modifier.overflow_priority(2),
                                content = || {
                                    Text("Share");
                                },
                            );
                            OutlinedButton(
                                on_click = || {},
                                modifier = Modifier.overflow_priority(1),
                                content = || {
                                    Text("Print");
                                },
                            );
                            TextButton(on_click = || {}, content = || Text("Export"));
                        },
                    );
                    Text(body.clone(), modifier = Modifier.readable_width(max_characters = 60));
                },
            );
        },
    );
}
