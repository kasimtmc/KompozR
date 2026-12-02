// src/app.kt: the app's UI, as a Compose app writes it.

package guide.start

import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.dp
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Alignment
import plyg.kompozr.ui.Modifier

@Kompozable
fun App() {
    var count by remember { mutableStateOf(0) }
    MaterialTheme {
        Surface(modifier = Modifier.fillMaxSize()) {
            Column(
                modifier = Modifier.fillMaxSize().padding(24.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Text("Hello, KompozR!", style = MaterialTheme.typography.headlineMedium)
                Text("Clicked $count times")
                Button(onClick = { count++ }) {
                    Text("Click me")
                }
            }
        }
    }
}
