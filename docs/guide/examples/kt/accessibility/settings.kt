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
