# This module's class keeps its name: the app's library finds it by name (FindClass) and calls its static methods
# as kompoz-net loads and as a WebSocket connects.
-keep class dev.kompozr.net.websocket.** {
    *;
}
