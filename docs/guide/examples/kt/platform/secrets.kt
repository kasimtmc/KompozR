package guide.platform

import kotlinx.coroutines.launch
import plyg.kompozr.foundation.*
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.secrets.*
import plyg.kompozr.ui.*

// A token kept in the system's secret store, under the app's id: its calls suspend and give a Result, and a key with
// nothing kept reads as null.
@Kompozable
fun TokenBox() {
    val store = remember { SecretStore() }
    val scope = rememberCoroutineScope()
    var status by remember { mutableStateOf("") }
    Column {
        Button(onClick = {
            scope.launch {
                val saved = store.setString("token", "abc123")
                status = if (saved.isSuccess) "Saved" else "Not saved: ${saved.exceptionOrNull()}"
            }
        }) { Text("Save") }
        Button(onClick = {
            scope.launch {
                val read = store.getString("token")
                status = if (read.isSuccess) "Token: ${read.getOrThrow() ?: "none"}" else "Not read: ${read.exceptionOrNull()}"
            }
        }) { Text("Read") }
        Button(onClick = {
            scope.launch {
                status = if (store.delete("token").getOrThrow()) "Deleted" else "Nothing to delete"
            }
        }) { Text("Delete") }
        Text(status)
    }
}
