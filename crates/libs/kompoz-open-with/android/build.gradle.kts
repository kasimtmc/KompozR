// KompozR's "open with" on Android (kompoz-open-with's Android half): KompozOpenWith, the activities that view a
// file, their icons, the one chosen started and the system's chooser. A module of its own beside the crate, so that an
// app without "open with" carries none of it: an app's Gradle project includes it as `:kompoz-open-with` (the
// showcase's settings.gradle.kts, what `cargo xtask new --android` writes).

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.open.with"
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
    // KompozR's core module, the app's always: its public API (KompozRuntime's context and activity, its file
    // provider's URIs …).
    compileOnly(project(":kompoz"))
}
