// The Kotlin half of KompozR's core WebSockets on Android (kompoz-net-websocket's module): KompozWebSocket (an
// SSLSocket). A module of its own, so that an app that fetches without WebSockets carries none of it: an app's Gradle
// project includes it as `:kompoz-net-websocket` where its crate is in the app's graph, which kompoz-net's
// `websocket` feature brings on Android (kompoz-http's WebSockets; the showcase's settings.gradle.kts, what
// `kompoz new --android` writes).

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.net.websocket"
    compileSdk {
        version = release(36)
    }

    defaultConfig {
        minSdk = 29
        // The class is found by name from the app's library (FindClass): R8 keeps its members.
        consumerProguardFiles("consumer-rules.pro")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}
