// A browser as compose-webview-multiplatform's sample writes one: the state with its settings, a navigator, the
// progress while it loads (`is LoadingState.Loading`), the title, back, forward, reload and an address to go to.

@Kompozable
fun Browser() {
    val state = rememberWebViewState("https://kotlinlang.org", extraSettings = { customUserAgentString = null })
    val navigator = rememberWebViewNavigator()
    var address by remember { mutableStateOf("https://kotlinlang.org") }
    Column(modifier = Modifier.fillMaxSize().safeDrawingPadding()) {
        Text(text = state.pageTitle ?: "-", modifier = Modifier.padding(8.dp), maxLines = 1)
        Row(verticalAlignment = Alignment.CenterVertically) {
            TextButton(onClick = { navigator.navigateBack() }, enabled = navigator.canGoBack) { Text("<") }
            TextButton(onClick = { navigator.navigateForward() }, enabled = navigator.canGoForward) { Text(">") }
            TextButton(onClick = { navigator.reload() }) { Text("Yenile") }
            OutlinedTextField(value = address, onValueChange = { address = it }, singleLine = true,
                              modifier = Modifier.weight(1f))
            TextButton(onClick = { navigator.loadUrl(address) }) { Text("Git") }
        }
        val loadingState = state.loadingState
        if (loadingState is LoadingState.Loading) {
            LinearProgressIndicator(progress = { loadingState.progress }, modifier = Modifier.fillMaxWidth())
        }
        WebView(state = state, modifier = Modifier.fillMaxSize(), navigator = navigator)
    }
}
