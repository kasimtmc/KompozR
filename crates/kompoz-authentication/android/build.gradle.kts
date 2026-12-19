// KompozR's authentication prompt on Android (kompoz-authentication's Android half): KompozAuthentication, the
// framework's BiometricPrompt over the app's activity, and Android 10's credential screen. A module of its own beside
// the crate, so that an app without the prompt carries none of it: an app's Gradle project includes it as
// `:kompoz-authentication` (the showcase's settings.gradle.kts, what `cargo xtask new --android` writes).

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.authentication"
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
    // KompozR's core module, the app's always: its public API (KompozRuntime's context and activity …).
    compileOnly(project(":kompoz"))
}
