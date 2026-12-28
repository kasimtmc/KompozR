package guide.accessibility

import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material.icons.core.Icons
import dev.kompozr.material.icons.core.Refresh
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier
import dev.kompozr.ui.Role
import dev.kompozr.ui.heading
import dev.kompozr.ui.semantics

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
