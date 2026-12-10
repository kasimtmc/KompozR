use kompoz::prelude::*;

#[kompozable]
pub fn Stopwatch() {
    let mut running = remember(mutable_state_of(false));
    let mut seconds = remember(mutable_state_of(0));
    // Started when `running` becomes true, cancelled when it changes again or the composable leaves.
    LaunchedEffect(running, {
        while running {
            delay(1000).await;
            seconds += 1;
        }
    });
    // Recomputed only when `seconds` changes, and only tells its readers when the result changes.
    let mut minutes = remember(derived_state_of(seconds / 60));
    Column(
        content = {
            Text(format!("{minutes} min {} s", seconds % 60));
            Button(on_click = { running = !running }, content = { Text(if running { "Stop" } else { "Start" }) });
        },
    );
}
