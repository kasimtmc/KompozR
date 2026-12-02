use kompoz::prelude::*;
use std::sync::Arc;

#[kompozable]
pub fn ExpandingCard() {
    let open = remember(|| mutable_state_of(false));
    // A value animated to its target whenever the target changes.
    let color = animate_color_as_state(
        if open.get() { Color(0xFFD0BCFF_i64) } else { Color(0xFFE7E0EC_i64) },
        Arc::new(tween(300)),
    );
    let padding = animate_dp_as_state(if open.get() { 24.dp() } else { 12.dp() });
    Column(
        modifier = Modifier
            .test_tag("card")
            .background(color.get())
            .clickable(on_click = || open.set(!open.get()))
            .padding(padding.get()),
        content = move || {
            Text("Details");
            // Content that comes in and goes out with a transition (fade and expand by default).
            AnimatedVisibility(open.get(), content = |_| Text("Shown when open"));
        },
    );
}
