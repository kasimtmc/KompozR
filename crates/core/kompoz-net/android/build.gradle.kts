// KompozR's core HTTP layer on Android (kompoz-net's Kotlin half): KompozHttp (each hop on Cronet's HttpEngine or
// HttpURLConnection) and KompozHttpEngine. A module of its own beside the crate, so that an app that fetches nothing
// carries none of it: an app's Gradle project includes it as `:kompoz-net` where its crate links kompoz-net
// (kompoz-http, network images, the media libraries; the showcase's settings.gradle.kts, what `kompoz new --android`
// writes). The WebSockets' KompozWebSocket is kompoz-net-websocket's module (`:kompoz-net-websocket`), which only
// kompoz-net's `websocket` feature brings.

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.net"
    compileSdk {
        version = release(36)
    }

    defaultConfig {
        minSdk = 29
        // The classes are found by name from the app's library (FindClass): R8 keeps these classes'.
        consumerProguardFiles("consumer-rules.pro")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    // KompozR's core module, the app's always: its public API (KompozRuntime's application context).
    compileOnly(project(":kompoz"))
}
