package guide.platform

import plyg.kompozr.foundation.*
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Modifier
import plyg.kompozr.webview.WebView
import plyg.kompozr.webview.rememberWebViewNavigator
import plyg.kompozr.webview.rememberWebViewState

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
