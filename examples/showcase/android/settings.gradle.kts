// The showcase on Android: the app (`:app`, dev.kompozr.showcase) and KompozR's Android side (`:kompoz`, the Kotlin
// half of kompoz-platform's android module), the Rust library built by cargo-ndk from the app's build.
// Offline: `./gradlew --offline assembleDebug` (or `cargo xtask android`).

pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
    }
}

rootProject.name = "kompozr-showcase"
include(":app")
include(":kompoz")
project(":kompoz").projectDir = file("../../../crates/kompoz-platform/android")
// The media engine (Media3's ExoPlayer: kompoz-media's android module), its own so that an app without media
// can leave it out (opening a media then says so).
include(":kompoz-media")
project(":kompoz-media").projectDir = file("../../../crates/kompoz-media/android")
// HLS, MPEG-DASH and Smooth Streaming (Media3's modules for them: kompoz-media-hls, -dash, -smoothstreaming's Android
// halves), each its own so that an app plays only the formats it includes.
include(":kompoz-media-hls")
project(":kompoz-media-hls").projectDir = file("../../../crates/kompoz-media-hls/android")
include(":kompoz-media-dash")
project(":kompoz-media-dash").projectDir = file("../../../crates/kompoz-media-dash/android")
include(":kompoz-media-smoothstreaming")
project(":kompoz-media-smoothstreaming").projectDir = file("../../../crates/kompoz-media-smoothstreaming/android")
// The WebView (android.webkit.WebView: kompoz-webview's android module) and FileKit's dialogs (the system's document
// and photo pickers: kompoz-filekit's), each its own so that an app without them carries none of it.
include(":kompoz-webview")
project(":kompoz-webview").projectDir = file("../../../crates/kompoz-webview/android")
include(":kompoz-filekit")
project(":kompoz-filekit").projectDir = file("../../../crates/kompoz-filekit/android")
// (stage 20) The system services, each a KompozR library with an Android module of its own beside its crate (its
// Kotlin, its manifest's components and permissions): an app includes those it uses. The secret store (KompozSecrets).
include(":kompoz-secrets")
project(":kompoz-secrets").projectDir = file("../../../crates/kompoz-secrets/android")
// The storage volumes (KompozStorageVolumes).
include(":kompoz-storage-volumes")
project(":kompoz-storage-volumes").projectDir = file("../../../crates/kompoz-storage-volumes/android")
// The authentication prompt (KompozAuthentication).
include(":kompoz-authentication")
project(":kompoz-authentication").projectDir = file("../../../crates/kompoz-authentication/android")
// The haptics engine (KompozHaptics).
include(":kompoz-haptics")
project(":kompoz-haptics").projectDir = file("../../../crates/kompoz-haptics/android")
// The cameras (KompozCamera; kompoz-qr's QrScanner reads them).
include(":kompoz-camera")
project(":kompoz-camera").projectDir = file("../../../crates/kompoz-camera/android")
// The app's notifications and long jobs (KompozNotifications, its receiver and foreground service).
include(":kompoz-notifications")
project(":kompoz-notifications").projectDir = file("../../../crates/kompoz-notifications/android")
