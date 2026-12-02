use kompoz::Icons;
use kompoz::prelude::*;
use kompoz::ui::semantics::Role;

#[kompozable]
pub fn WifiSettings() {
    let wifi = remember(|| mutable_state_of(true));
    Column(
        content = || {
            // A heading: screen readers can jump from one to the next.
            Text("Network", modifier = Modifier.semantics(|c| c.heading()));
            // One node for the whole row: its label, its state (on/off) and its action, as a switch.
            Row(
                modifier = Modifier
                    .fill_max_width()
                    .toggleable(wifi.get(), role = Some(Role::Switch), on_value_change = |on| wifi.set(on))
                    .padding(16.dp()),
                content = || {
                    Text("Wi-Fi", modifier = Modifier.weight(1.0));
                    Switch(wifi.get(), None);
                },
            );
            // An icon says what it does with its content description.
            IconButton(
                on_click = || {},
                content = || VectorIcon(Icons::Filled::Refresh(), Some("Scan again".to_string())),
            );
        },
    );
}
