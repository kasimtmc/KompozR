package guide.platform

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import com.multiplatform.webview.web.WebView
import com.multiplatform.webview.web.rememberWebViewNavigator
import com.multiplatform.webview.web.rememberWebViewState

// A web page in the UI, by the platform's own engine; its state says what it shows.
@Composable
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
