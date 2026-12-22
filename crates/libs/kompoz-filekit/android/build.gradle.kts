// KompozR's FileKit on Android (kompoz-filekit's android.rs's Kotlin half): KompozFiles, a transparent activity
// starting the system's document and photo pickers, and the `content://` files they give read and written for native
// code. A module of its own beside `:kompoz`, so that an app without file dialogs carries none of it: an app's Gradle
// project includes it as `:kompoz-filekit` (examples/showcase/android's settings.gradle.kts, what
// `cargo xtask new --android` writes); without it a dialog says it can't be shown.

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.filekit"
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
    // KompozR's core module, the app's always: the application's context (KompozRuntime.applicationContext) files
    // are reached with, the app's activity (KompozRuntime.activity) a dialog is started from.
    compileOnly(project(":kompoz"))
}
