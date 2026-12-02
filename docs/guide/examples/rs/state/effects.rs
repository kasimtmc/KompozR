use kompoz::prelude::*;

#[kompozable]
pub fn Stopwatch() {
    let running = remember(|| mutable_state_of(false));
    let seconds = remember(|| mutable_state_of(0));
    // Started when `running` becomes true, cancelled when it changes again or the composable leaves.
    LaunchedEffect(running.get(), async {
        while running.get() {
            delay(1000).await;
            seconds.set(seconds.get() + 1);
        }
    });
    // Recomputed only when `seconds` changes, and only tells its readers when the result changes.
    let minutes = remember(|| derived_state_of(move || seconds.get() / 60));
    Column(
        content = move || {
            Text(format!("{} min {} s", minutes.get(), seconds.get() % 60));
            Button(
                on_click = move || running.set(!running.get()),
                content = move || Text(if running.get() { "Stop" } else { "Start" }),
            );
        },
    );
}
