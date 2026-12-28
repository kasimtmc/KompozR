package guide.platform

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier
import dev.kompozr.webview.WebView
import dev.kompozr.webview.rememberWebViewNavigator
import dev.kompozr.webview.rememberWebViewState

// A web page in the UI, by the platform's own engine; its state says what it shows.
@Kompozable
fun Browser() {
    val state = rememberWebViewState("https://example.org")
    val navigator = rememberWebViewNavigator()
    Column {
        Row {
            Button(onClick = { navigator.navigateBack() }, enabled = navigator.canGoBack) { Text("Back") }
            Text(state.pageTitle ?: "Loading…")
        }
        WebView(state = state, navigator = navigator, modifier = Modifier.fillMaxSize())
    }
}
