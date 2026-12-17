package guide.layout

import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.dp
import plyg.kompozr.material.icons.core.Add
import plyg.kompozr.material.icons.core.Email
import plyg.kompozr.material.icons.core.Icons
import plyg.kompozr.material.icons.core.Settings
import plyg.kompozr.material.icons.core.Star
import plyg.kompozr.material3.*
import plyg.kompozr.material3.adaptive.navigation.suite.*
import plyg.kompozr.runtime.*
import plyg.kompozr.scaling.*
import plyg.kompozr.ui.Modifier

// An app's shell that scales smoothly: a bar on a narrow window, a rail on a wider one where the screen fits beside
// it, the change gliding; the window can't be made smaller than the screen needs (its labels on one line, its cards
// whole, the button not over them).
@Kompozable
fun SmoothShell(onAdd: () -> Unit) {
    var tab by remember { mutableStateOf(0) }
    val tabs = listOf("Inbox" to Icons.Filled.Email, "Starred" to Icons.Filled.Star, "Settings" to Icons.Filled.Settings)
    SmoothScaling {
        // (the items take the same type: the suite's bar items or rail items)
        val type = smoothNavigationSuiteType()
        NavigationSuiteScaffold(
            navigationSuiteType = type,
            navigationItems = {
                tabs.forEachIndexed { i, (label, icon) ->
                    NavigationSuiteItem(selected = tab == i, onClick = { tab = i },
                                        icon = { Icon(icon, contentDescription = null) }, label = { Text(label) },
                                        navigationSuiteType = type)
                }
            },
        ) {
            Scaffold(floatingActionButton = { FloatingActionButton(onClick = onAdd) { Icon(Icons.Filled.Add, contentDescription = "Add") } }) { padding ->
                Column(
                    modifier = Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    Text("Three messages, one of them starred and two unread", style = MaterialTheme.typography.titleMedium)
                    for (n in 1..3) {
                        Card(modifier = Modifier.fillMaxWidth().height(120.dp)) { Text("Message $n", modifier = Modifier.padding(16.dp)) }
                    }
                }
            }
        }
    }
}
