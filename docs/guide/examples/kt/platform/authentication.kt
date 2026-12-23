package guide.platform

import kotlinx.coroutines.launch
import dev.kompozr.authentication.*
import dev.kompozr.foundation.*
import dev.kompozr.lifecycle.rememberIsTopResumedActivity
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A note shown once the user proved it is them. While it is shown, screenshots, recordings and the recents screen
// don't have the window; as the swipe to the recents screen starts, the note is covered.
@Kompozable
fun LockedNote(note: String) {
    val authenticator = LocalAuthenticator.current
    val scope = rememberCoroutineScope()
    val inFront = rememberIsTopResumedActivity()
    var open by remember { mutableStateOf(false) }
    var status by remember { mutableStateOf("Locked") }
    Column {
        if (open) {
            Text(if (inFront) note else "•••", Modifier.secureWindow())
            Button(onClick = { open = false }) { Text("Lock") }
        } else {
            Text(status)
            Button(onClick = {
                scope.launch {
                    val result = authenticator.authenticate(AuthenticationRequest(title = "Show the note"))
                    open = result is AuthenticationResult.Succeeded
                    status = when (result) {
                        is AuthenticationResult.Failed -> "Not unlocked: ${result.reason}"
                        else -> "Locked"
                    }
                }
            }) { Text("Unlock") }
        }
    }
}
