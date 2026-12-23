package guide.text

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*

@Kompozable
fun NameField() {
    var name by remember { mutableStateOf("") }
    Column {
        // The field shows `name`; what the user types comes back through onValueChange.
        OutlinedTextField(
            value = name,
            onValueChange = { name = it.take(20) },
            label = { Text("Name") },
            singleLine = true,
        )
        Text("${name.length} / 20")
        if (name.isNotBlank()) Text("Hello, $name")
    }
}
