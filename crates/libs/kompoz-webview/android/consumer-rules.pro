# KompozR's WebView class and its native methods keep their names: the app's library finds it by name (FindClass)
# and registers its natives (RegisterNatives) as it loads.
-keep class dev.kompozr.webview.KompozWebView {
    native <methods>;
    *;
}
