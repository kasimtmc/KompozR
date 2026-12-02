# 11. Accessibility

Screen readers and other assistive technologies read the *semantics tree*: what each element is, says, holds and does. KompozR gives it to each platform's own accessibility API: AT-SPI on Linux (Orca), UI Automation on Windows (Narrator, NVDA), NSAccessibility on macOS (VoiceOver), Android's accessibility nodes (TalkBack) and ARIA in the web page's DOM. Material's and foundation's components describe themselves; your own UI says what it is with `Modifier.semantics`, and with `clickable`, `toggleable` and `selectable`, which give their role and state.

<!-- example: kt/accessibility/settings.kt -->
```kotlin
package guide.accessibility

import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.dp
import plyg.kompozr.material.icons.core.Icons
import plyg.kompozr.material.icons.core.Refresh
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Modifier
import plyg.kompozr.ui.Role
import plyg.kompozr.ui.heading
import plyg.kompozr.ui.semantics

@Kompozable
fun WifiSettings() {
    var wifi by remember { mutableStateOf(true) }
    Column {
        // A heading: screen readers can jump from one to the next.
        Text("Network", modifier = Modifier.semantics { heading() })
        // One node for the whole row: its label, its state (on/off) and its action, as a switch.
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .toggleable(value = wifi, role = Role.Switch, onValueChange = { wifi = it })
                .padding(16.dp),
        ) {
            Text("Wi-Fi", modifier = Modifier.weight(1f))
            Switch(checked = wifi, onCheckedChange = null)
        }
        // An icon says what it does with its content description.
        IconButton(onClick = {}) { Icon(Icons.Filled.Refresh, contentDescription = "Scan again") }
    }
}
```

<!-- example: rs/accessibility/settings.rs -->
```rust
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
```

What makes a UI accessible:

- A **content description** for each image or icon that means something (`contentDescription = null` for decorative ones).
- **One node per thing a user acts on**: a row with a label and a switch is one toggleable row (as above), not two nodes; `Modifier.semantics(mergeDescendants = true)` merges a group's texts into one.
- **Roles and states**: `role = Role.Switch`, `Role.Checkbox`, `Role.Tab`…; `stateDescription` where the state isn't plain on/off.
- **Headings** (`heading()`), **traversal order** (`isTraversalGroup`, `traversalIndex`), **live regions** (`liveRegion`) for text that changes on its own, **custom actions** (`customActions`).
- **Text size**: text in `sp` follows the system's font scale (each platform's setting), so don't fix heights that hold text.
- Touch targets of at least 48 dp: Material's components keep to it (`minimumInteractiveComponentSize`).

The semantics tree is also what tests find nodes by (part 12): a test that finds your button by its text or description checks that a screen reader can find it too.
