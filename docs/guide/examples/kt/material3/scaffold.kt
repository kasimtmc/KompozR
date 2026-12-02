package guide.material

import kotlinx.coroutines.launch
import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.dp
import plyg.kompozr.material.icons.core.Add
import plyg.kompozr.material.icons.core.Icons
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Modifier

@OptIn(ExperimentalMaterial3Api::class)
@Kompozable
fun NotesScreen() {
    val snackbars = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()
    var notes by remember { mutableStateOf(listOf<String>()) }
    Scaffold(
        topBar = { TopAppBar(title = { Text("Notes") }) },
        snackbarHost = { SnackbarHost(snackbars) },
        floatingActionButton = {
            FloatingActionButton(onClick = {
                notes = notes + "Note ${notes.size + 1}"
                scope.launch { snackbars.showSnackbar("Note added") }
            }) {
                Icon(Icons.Filled.Add, contentDescription = "Add a note")
            }
        },
    ) { padding ->
        // The content gets the space the bars leave as padding.
        Column(modifier = Modifier.padding(padding).padding(16.dp)) {
            if (notes.isEmpty()) Text("No notes yet")
            notes.forEach { Text(it) }
        }
    }
}
