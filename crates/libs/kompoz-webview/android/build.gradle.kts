// KompozR's WebView on Android (kompoz-webview's android.rs's Kotlin half): KompozWebView, an android.webkit.WebView
// in the app's activity drawing into an ImageReader for KompozR to draw. A module of its own beside `:kompoz`, so
// that an app without a WebView carries none of it: an app's Gradle project includes it as `:kompoz-webview`
// (examples/showcase/android's settings.gradle.kts, what `cargo xtask new --android` writes); without it a WebView
// says pages can't be shown.

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.webview"
    compileSdk {
        version = release(36)
    }

    defaultConfig {
        minSdk = 29
        // The natives are registered by name from the app's library (RegisterNatives): R8 keeps these classes'.
        consumerProguardFiles("consumer-rules.pro")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    // KompozR's core module, the app's always: the app's activity (KompozRuntime.activity) the pages are laid out
    // in, its view (KompozActivity.kompozView) the keyboard's focus goes back to.
    compileOnly(project(":kompoz"))
}
